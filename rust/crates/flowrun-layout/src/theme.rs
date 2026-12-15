//! The editor's node palette, ported from `colors.scala`.
//!
//! `FlowRunTheme` is a plain data structure here: the wasm boundary will hand it
//! over from JavaScript once the editor is wired up.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Color {
    pub fill: String,
    pub border: String,
    pub font: String,
}

impl Color {
    pub fn new(fill: &str, border: &str, font: &str) -> Self {
        Color {
            fill: fill.to_string(),
            border: border.to_string(),
            font: font.to_string(),
        }
    }

    /// `fillcolor="…" color="…" fontcolor="…"`
    pub fn graphviz_colors(&self) -> String {
        format!(
            "fillcolor=\"{}\" color=\"{}\" fontcolor=\"{}\"",
            self.fill, self.border, self.font
        )
    }

    pub fn light_blue() -> Self {
        Color::new("#D9F6E5", "#3A8C68", "#1B4332")
    }

    pub fn blue() -> Self {
        Color::new("#E0E7FF", "#6366F1", "#1E1B4B")
    }

    pub fn dark_blue() -> Self {
        Color::new("#C7D2FE", "#4F46E5", "#1E1B4B")
    }

    pub fn yellow() -> Self {
        Color::new("#FFF0C2", "#D38A11", "#713F12")
    }

    pub fn green() -> Self {
        Color::new("#D9F6E5", "#258139", "#1B4332")
    }

    pub fn grey() -> Self {
        Color::new("#E5E7EB", "#94A3B8", "#334155")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowRunTheme {
    pub font_name: String,
    pub start_end_node: Color,
    pub declare_node: Color,
    pub assign_node: Color,
    pub io_node: Color,
    pub loop_node: Color,
    pub call_node: Color,
    pub comment_node: Color,
}

impl Default for FlowRunTheme {
    fn default() -> Self {
        FlowRunTheme {
            font_name: "Courier New".to_string(),
            start_end_node: Color::light_blue(),
            declare_node: Color::blue(),
            assign_node: Color::dark_blue(),
            io_node: Color::blue(),
            loop_node: Color::yellow(),
            call_node: Color::blue(),
            comment_node: Color::grey(),
        }
    }
}
