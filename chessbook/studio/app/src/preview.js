// Tells the editor what the user does in the page, and does in it what the
// editor asks. The messages are read in preview.rs.
(() => {
    const isMac = !window.chrome?.webview;
    // Taken before any script of the book runs, which could put another there.
    const port = isMac ? window.webkit.messageHandlers.ipc : window.chrome.webview;
    const send = port.postMessage.bind(port);
    const tell = message => send($SECRET + message);
    const keys = $KEYS;

    const style = new CSSStyleSheet();
    style.replaceSync($STYLE);
    const sheet = new CSSStyleSheet();
    sheet.replaceSync($SHEET);
    document.adoptedStyleSheets = [style, sheet];

    addEventListener('keydown', event => {
        if (!event.isTrusted || event.getModifierState('AltGraph')) return;
        const written = ((isMac ? event.metaKey : event.ctrlKey) ? 'Ctrl+' : '')
            + (isMac && event.ctrlKey ? 'Meta+' : '')
            + (event.altKey ? 'Alt+' : '')
            + (event.shiftKey ? 'Shift+' : '')
            + (event.key.length === 1 ? event.key.toLowerCase() : event.key);
        if (keys.includes(written)) {
            event.preventDefault();
            tell('keys ' + written);
        }
    }, true);
    // A touchpad turns by little at a time.
    let turned = 0;
    addEventListener('wheel', event => {
        if (!event.isTrusted || !(isMac ? event.metaKey : event.ctrlKey)) return;
        event.preventDefault();
        turned += event.deltaY;
        if (Math.abs(turned) >= 50) {
            tell(turned < 0 ? 'zoom in' : 'zoom out');
            turned = 0;
        }
    }, { capture: true, passive: false });
    // What follows is about the chapter, not a page inside it.
    if (self !== top) return;

    addEventListener('load', () => tell('ready'));
    addEventListener('afterprint', () => tell('printed'));

    addEventListener('click', event => {
        if (!event.isTrusted) return;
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
