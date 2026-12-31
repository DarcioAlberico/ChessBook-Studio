//! What `pluginhunspell.py` calls of the library of Hunspell, with the same
//! names. The words are known by the dictionaries that the program itself uses.

use std::ffi::{CStr, CString, c_char, c_int};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::ptr;

use studio_book::Lexicon;

/// A dictionary that was opened, or none when its files could not be read.
pub struct Handle(Option<Lexicon>);

/// A panic must not go into the program that called.
fn guarded<T>(otherwise: T, work: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(otherwise)
}

/// The text at a pointer, if there is one.
///
/// # Safety
///
/// The pointer is null or one to a text that ends in zero.
unsafe fn text(pointer: *const c_char) -> String {
    if pointer.is_null() {
        return String::new();
    }
    // SAFETY: as the caller promises.
    unsafe { CStr::from_ptr(pointer) }.to_string_lossy().into_owned()
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    // Windows takes a path with this at the beginning as it is written.
    let is_verbatim = cfg!(windows) && path.starts_with(r"\\?\");
    let path = PathBuf::from(if is_verbatim { path.replace('/', r"\") } else { path.into() });
    std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))
}

fn open(rules: &str, words: &str) -> Result<Lexicon, String> {
    Lexicon::new(&read(rules)?, &read(words)?)
}

/// Opens a dictionary. The handle is never null: one whose files cannot be read
/// knows no word.
///
/// # Safety
///
/// Each path is null or a text that ends in zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Hunspell_create(
    rules: *const c_char,
    words: *const c_char,
) -> *mut Handle {
    // SAFETY: as the caller promises.
    let (rules, words) = unsafe { (text(rules), text(words)) };
    let lexicon = guarded(Err("the dictionary is wrong".into()), || open(&rules, &words));
    let lexicon = lexicon.inspect_err(|error| eprintln!("hunspell: {error}")).ok();
    Box::into_raw(Box::new(Handle(lexicon)))
}

/// # Safety
///
/// The handle is null or one of [`Hunspell_create`], and is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Hunspell_destroy(handle: *mut Handle) {
    if !handle.is_null() {
        // SAFETY: as the caller promises.
        drop(unsafe { Box::from_raw(handle) });
    }
}

/// How the words are to be written here: always the same, whatever the files of
/// the dictionary have.
#[unsafe(no_mangle)]
pub extern "C" fn Hunspell_get_dic_encoding(_: *mut Handle) -> *const c_char {
    c"UTF-8".as_ptr()
}

/// Whether a word is right: 1 or 0.
///
/// # Safety
///
/// The handle is null or one of [`Hunspell_create`], and the word is null or a
/// text that ends in zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Hunspell_spell(handle: *const Handle, word: *const c_char) -> c_int {
    // SAFETY: as the caller promises.
    let (handle, word) = unsafe { (handle.as_ref(), text(word)) };
    let Some(lexicon) = handle.and_then(|it| it.0.as_ref()) else { return 0 };
    c_int::from(guarded(false, || lexicon.has(&word)))
}

/// Puts at `list` what may have been meant by a word, and says how many they are.
///
/// # Safety
///
/// As in [`Hunspell_spell`], and `list` can be written to.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Hunspell_suggest(
    handle: *const Handle,
    list: *mut *mut *mut c_char,
    word: *const c_char,
) -> c_int {
    // SAFETY: as the caller promises.
    let (handle, word) = unsafe { (handle.as_ref(), text(word)) };
    let lexicon = handle.and_then(|it| it.0.as_ref());
    let found = lexicon.map(|it| guarded(Vec::new(), || it.suggest(&word))).unwrap_or_default();
    let found = found.into_iter().filter_map(|it| Some(CString::new(it).ok()?.into_raw()));
    let found: Box<[*mut c_char]> = found.collect();
    let count = found.len();
    let first = if count == 0 { ptr::null_mut() } else { Box::into_raw(found).cast() };
    // SAFETY: as the caller promises.
    unsafe { *list = first };
    count as c_int
}

/// # Safety
///
/// What is at `list` and its `count` are the ones of [`Hunspell_suggest`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Hunspell_free_list(
    _: *mut Handle,
    list: *mut *mut *mut c_char,
    count: c_int,
) {
    // SAFETY: as the caller promises. What was freed is null, and is not again.
    unsafe {
        if list.is_null() || (*list).is_null() {
            return;
        }
        let words = ptr::slice_from_raw_parts_mut(*list, count as usize);
        *list = ptr::null_mut();
        for word in Box::from_raw(words) {
            drop(CString::from_raw(word));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(folder: &std::path::Path) -> *mut Handle {
        let path = |name: &str| CString::new(folder.join(name).to_str().unwrap()).unwrap();
        // SAFETY: both are texts that end in zero.
        unsafe { Hunspell_create(path("a.aff").as_ptr(), path("a.dic").as_ptr()) }
    }

    #[test]
    fn a_dictionary_is_asked_as_the_launcher_does_it() {
        let folder = std::env::temp_dir().join(format!("launcher-é-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.aff"), b"SET ISO8859-1\nTRY aeo\n").unwrap();
        std::fs::write(folder.join("a.dic"), b"2\ncavalo\npe\xE3o\n").unwrap();
        let handle = opened(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        let mut list = ptr::null_mut();
        // SAFETY: the handle is a good one until it is destroyed.
        unsafe {
            assert_eq!(text(Hunspell_get_dic_encoding(handle)), "UTF-8");
            assert_eq!(Hunspell_spell(handle, c"peão".as_ptr()), 1);
            assert_eq!(Hunspell_spell(handle, c"cavallo".as_ptr()), 0);
            let count = Hunspell_suggest(handle, &mut list, c"cavallo".as_ptr());
            assert_eq!((count, text(*list)), (1, "cavalo".into()));
            Hunspell_free_list(handle, &mut list, count);
            assert!(list.is_null());
            assert_eq!(Hunspell_suggest(handle, &mut list, c"xyzwq".as_ptr()), 0);
            Hunspell_free_list(handle, &mut list, 0);
            Hunspell_destroy(handle);
        }
    }

    #[test]
    fn a_dictionary_that_is_not_there_knows_no_word() {
        let handle = opened(std::path::Path::new("nowhere"));
        let mut list = ptr::null_mut();
        // SAFETY: the handle is a good one until it is destroyed.
        unsafe {
            assert!(!handle.is_null());
            assert_eq!(Hunspell_spell(handle, c"a".as_ptr()), 0);
            assert_eq!(Hunspell_suggest(handle, &mut list, c"a".as_ptr()), 0);
            Hunspell_destroy(handle);
        }
    }
}
