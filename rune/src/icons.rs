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
