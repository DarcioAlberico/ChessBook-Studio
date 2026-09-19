import pytest

from sigil_chess.core.glossary import (
    SEED_RULES,
    GlossaryError,
    Rule,
    apply_rules,
    expand_square_placeholder,
    find_matches,
    format_rules,
    load_rules,
    match_case,
    merge_rules,
    order_rules,
    parse_rules,
    rules_for,
    scope_matches,
    untranslated_terms,
)

# --------------------------------------------------------------------------
# File format
# --------------------------------------------------------------------------

SAMPLE = """
# comment lines are fine
escopo = 'pt'

substituicoes = [
    ('rook', 'torre'),
    ('(D)', '', 'cleanup'),
    ('torre', 'castle', 'suggestion', 1),
    ('×', 'x', 'automatic', 0, '*'),
    ('@casa@-rook', 'rook on @casa@'),
    ('bad', 'kind', 'whatever'),
    ('too', 'many', 'fields', 0, 'pt', 'x'),
    'not a tuple',
    ('', 'empty pattern'),
]
"""


def test_parse_rules_reads_every_field_and_the_file_default_scope():
    rules = parse_rules(SAMPLE)

    assert rules[0] == Rule("rook", "torre", "suggestion", 0, "pt")
    assert rules[1] == Rule("(D)", "", "cleanup", 0, "pt")
    assert rules[2] == Rule("torre", "castle", "suggestion", 1, "pt")
    assert rules[3] == Rule("×", "x", "automatic", 0, "*")
    assert rules[4].pattern == "@casa@-rook"
    # an unknown kind is a suggestion; malformed entries are skipped
    assert rules[5].kind == "suggestion"
    assert len(rules) == 6


def test_parse_rules_reads_the_older_accented_format_and_portuguese_kinds():
    text = "\r\n".join(
        [
            "substituições = [",
            "('tower', 'torre'),",
            "('cheque', 'xeque', 'automatico'),",
            "('(D)', '', 'limpeza'),",
            "('rook', 'torre', 'sugestão'),",
            "'uma string solta',",
            "]",
            "",
        ]
    )
    rules = parse_rules(text)

    assert [rule.kind for rule in rules] == ["suggestion", "automatic", "cleanup", "suggestion"]
    assert rules[0].scope == ""
    assert parse_rules("escopo_padrao = 'it'\nrules = [('a', 'b')]")[0].scope == "it"


def test_parse_rules_never_executes_and_rejects_non_lists():
    with pytest.raises(GlossaryError):
        parse_rules("substituicoes = __import__('os').getcwd()")
    with pytest.raises(GlossaryError):
        parse_rules("x = 1")
    with pytest.raises(GlossaryError):
        parse_rules("substituicoes = [(")


def test_format_rules_round_trips_through_parse(tmp_path):
    rules = parse_rules(SAMPLE)
    text = format_rules(rules, default_scope="pt")
    path = tmp_path / "glossary.txt"
    path.write_text(text, encoding="utf-8")

    assert load_rules(str(path)) == rules
    assert load_rules(str(tmp_path / "missing.txt")) == []


# --------------------------------------------------------------------------
# Scope and selection
# --------------------------------------------------------------------------


def test_scope_matches_target_direction_and_wildcards():
    assert scope_matches("", "en", "it")
    assert scope_matches("*", "en", "it")
    assert scope_matches("pt", "en", "pt")
    assert scope_matches("pt", "en", "pt-BR")
    assert not scope_matches("pt", "en", "it")
    assert scope_matches("en>pt", "en", "pt")
    assert not scope_matches("en>pt", "ru", "pt")
    assert not scope_matches("en>pt", "en", "es")
    # unknown target keeps everything; unknown source keeps directions
    assert scope_matches("pt", None, None)
    assert scope_matches("en>pt", None, "pt")


def test_rules_for_filters_by_kind_and_pair_and_expands_squares():
    rules = [
        Rule("(D)", "", "cleanup"),
        Rule("movimento", "lance", "automatic", 0, "pt"),
        Rule("@casa@-rook", "rook on @casa@", "automatic", 0, "*"),
    ]

    assert rules_for(rules, kind="cleanup") == [rules[0]]
    assert rules_for(rules, kind="automatic", source="en", target="it") == expand_square_placeholder(rules[2])
    automatic_pt = rules_for(rules, kind="automatic", source="en", target="pt")
    assert automatic_pt[0] == rules[1]
    assert len(automatic_pt) == 65
    assert automatic_pt[1] == Rule("a1-rook", "rook on a1", "automatic", 0, "*")


def test_merge_rules_lets_the_user_override_the_seed():
    user = [Rule("rook", "torre grande", "suggestion", 0, "pt"), Rule("king", "REI")]
    merged = merge_rules(user, SEED_RULES)

    assert merged[:2] == user
    assert not any(rule.pattern == "rook" and rule.scope == "pt" and rule not in user for rule in merged)
    assert any(rule.pattern == "rook" and rule.scope == "it" for rule in merged)
    assert not any(rule.pattern == "king" and rule not in user for rule in merged)


def test_seed_rules_are_english_suggestions_for_a_named_target():
    assert SEED_RULES
    for rule in SEED_RULES:
        assert rule.kind == "suggestion"
        assert rule.scope in {"pt", "es", "fr", "de", "it", "ru"}
        assert rule.pattern.isascii()


# --------------------------------------------------------------------------
# Matching and application
# --------------------------------------------------------------------------


def test_find_matches_respects_word_boundaries_and_case_rules():
    assert find_matches("a pin, opinion, PIN!", "pin") == [(2, 5), (16, 19)]
    assert find_matches("Rook and rook", "Rook") == [(0, 4)]
    assert find_matches("(D) and (D)", "(D)") == [(0, 3), (8, 11)]
    assert find_matches("de de de", "de de") == [(0, 5)]
    assert find_matches("", "x") == []


def test_matches_index_the_original_text_not_a_case_folded_copy():
    text = "İstanbul rook"  # 'İ'.lower() is two code points
    (start, end), = find_matches(text, "rook")
    assert text[start:end] == "rook"


def test_match_case_carries_the_matched_case():
    assert match_case("rook", "torre") == "torre"
    assert match_case("Rook", "torre") == "Torre"
    assert match_case("ROOK", "torre") == "TORRE"
    assert match_case("R", "torre") == "Torre"


def test_order_rules_priority_then_length_then_position():
    rules = [Rule("ab", "1"), Rule("abcd", "2"), Rule("x", "3", priority=5), Rule("abcd", "4")]
    assert [rule.replacement for rule in order_rules(rules)] == ["3", "2", "4", "1"]


def test_apply_rules_freezes_replacements_so_rules_cannot_undo_each_other():
    rules = [
        Rule("brancas está", "brancas estão"),
        Rule("Rei das brancas estão", "Rei das brancas está"),
    ]
    assert apply_rules("O Rei das brancas estão bem; as brancas está", rules) == (
        "O Rei das brancas está bem; as brancas estão"
    )
    assert apply_rules("O Rei das brancas estão bem", list(reversed(rules))) == (
        "O Rei das brancas está bem"
    )


def test_apply_rules_specific_before_generic_and_empty_replacement():
    rules = [Rule("verificação", "xeque"), Rule("da verificação intermediária", "do xeque intermediário")]
    assert apply_rules("depois da verificação intermediária", rules) == "depois do xeque intermediário"
    assert apply_rules("Diagram (D) here", [Rule("(D)", "")]) == "Diagram  here"
    assert apply_rules("", rules) == ""
    assert apply_rules("text", []) == "text"


def test_untranslated_terms_reports_english_left_in_the_translation():
    suggestions = rules_for(SEED_RULES, kind="suggestion", target="pt")
    left = untranslated_terms("As brancas jogam rook e file, sem check.", suggestions)
    assert [rule.pattern for rule in left] == ["check", "rook", "file"]
    assert untranslated_terms("As brancas jogam torre.", suggestions) == []
