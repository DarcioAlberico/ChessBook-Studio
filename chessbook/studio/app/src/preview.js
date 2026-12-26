// Tells the editor what the user does in the page, and does in it what the
// editor asks. The messages are read in preview.rs.
(() => {
    const tell = message => window.ipc.postMessage(message);

    addEventListener('keydown', event => {
        const name = { s: 'save', f: 'find' }[event.key.toLowerCase()];
        if (name && (event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey) {
            event.preventDefault();
            tell(name);
        }
    });
    // What follows is about the chapter, not a page inside it.
    if (self !== top) return;

    addEventListener('load', () => tell('ready'));

    addEventListener('click', event => {
        const link = event.target.closest('a');
        const href = link?.getAttribute('href')
            ?? link?.getAttributeNS('http://www.w3.org/1999/xlink', 'href');
        if (href) {
            const [page, mark] = new URL(href, location.href).href.split('#');
            if (mark && page === location.href.split('#')[0]) {
                tell('mark ' + decodeURIComponent(mark));
            }
            return;
        }
        // The end of a selection is a click too.
        if (!getSelection().isCollapsed) return;
        let element = event.target;
        let node = '';
        const caret = document.caretRangeFromPoint(event.clientX, event.clientY);
        const text = caret?.startContainer;
        if (text?.nodeType === Node.TEXT_NODE && element.contains(text)) {
            element = text.parentElement;
            node = ` ${[...element.childNodes].indexOf(text)} ${caret.startOffset}`;
        }
        const path = [];
        for (; element.parentElement; element = element.parentElement) {
            path.unshift([...element.parentElement.children].indexOf(element));
        }
        tell('spot ' + path.join('.') + node);
    });

    // Scrolls to an element, unless it is in sight. In one taller than the
    // window, to the child the cursor comes after.
    window.showElement = (path, before) => {
        let element = document.documentElement;
        for (const step of path) {
            element = element.children[step] ?? element;
        }
        let box = element.getBoundingClientRect();
        const isTall = () => box.height > innerHeight;
        if (isTall() && before > 0 && element.children[before - 1]) {
            element = element.children[before - 1];
            box = element.getBoundingClientRect();
        }
        const isWhole = box.top >= 0 && box.bottom <= innerHeight;
        const fills = box.top <= 0 && box.bottom >= innerHeight;
        if (!isWhole && !fills) {
            element.scrollIntoView({ block: isTall() ? 'start' : 'center' });
        }
    };
})();
