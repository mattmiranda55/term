use rune::Icon;

pub static PLUS: Icon = Icon {
    name: "plus",
    view: 16.0,
    body: r#"<path d="M8 3V13M3 8H13" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
};
pub static MINUS: Icon = Icon {
    name: "minus",
    view: 16.0,
    body: r#"<path d="M3 8H13" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
};
pub static CLOSE: Icon = Icon {
    name: "close",
    view: 16.0,
    body: r#"<path d="M4 4L12 12M12 4L4 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>"#,
};
pub static SIDEBAR: Icon = Icon {
    name: "sidebar",
    view: 16.0,
    body: r#"<rect x="1.8" y="3" width="12.4" height="10" rx="2.2" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M6.2 3V13" stroke="currentColor" stroke-width="1.2"/>"#,
};
pub static SEARCH: Icon = Icon {
    name: "search",
    view: 16.0,
    body: r#"<circle cx="7" cy="7" r="4.2" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M10.2 10.2L13.4 13.4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
};
pub static CONNECT: Icon = Icon {
    name: "connect",
    view: 16.0,
    body: r#"<path d="M4.5 11.5L11.5 4.5M6 4.5H11.5V10" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
