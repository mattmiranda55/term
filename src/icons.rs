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
pub static POP_OUT: Icon = Icon {
    name: "pop-out",
    view: 16.0,
    body: r#"<path d="M5.5 4.5V4A1.5 1.5 0 0 1 7 2.5H12.5A1.5 1.5 0 0 1 14 4V8.5A1.5 1.5 0 0 1 12.5 10H12" fill="none" stroke="currentColor" stroke-width="1.2"/><rect x="2" y="6" width="8.5" height="7" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M2 8.4H10.5" stroke="currentColor" stroke-width="1.2"/>"#,
};
pub static CONNECT: Icon = Icon {
    name: "connect",
    view: 16.0,
    body: r#"<path d="M4.5 11.5L11.5 4.5M6 4.5H11.5V10" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static UP: Icon = Icon {
    name: "up",
    view: 16.0,
    body: r#"<path d="M3.5 10.5L8 6L12.5 10.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static DOWN: Icon = Icon {
    name: "down",
    view: 16.0,
    body: r#"<path d="M3.5 5.5L8 10L12.5 5.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static TEMPLATE: Icon = Icon {
    name: "template",
    view: 16.0,
    body: r#"<path d="M5.5 2.8C3.8 2.8 4.4 5.2 4 6.6C3.8 7.4 3.2 8 2.4 8C3.2 8 3.8 8.6 4 9.4C4.4 10.8 3.8 13.2 5.5 13.2M10.5 2.8C12.2 2.8 11.6 5.2 12 6.6C12.2 7.4 12.8 8 13.6 8C12.8 8 12.2 8.6 12 9.4C11.6 10.8 12.2 13.2 10.5 13.2" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#,
};
pub static LAYOUT: Icon = Icon {
    name: "layout",
    view: 16.0,
    body: r#"<rect x="1.8" y="2.8" width="12.4" height="10.4" rx="2" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M8 3V13M8 8H14" stroke="currentColor" stroke-width="1.4"/>"#,
};
