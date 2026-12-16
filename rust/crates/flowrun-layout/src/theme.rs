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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolStyle {
    /// Original FlowRun shapes (`invtrapezium`/`trapezium` IO, `parallelogram` comment, `box` declare/call).
    Classic,
    /// ISO 5807 / ANSI standard flowchart symbols:
    /// - Begin/End: `ellipse` (Terminator)
    /// - Declare: `hexagon` (Preparation)
    /// - Assign: `box` (Process)
    /// - Input / Output: `parallelogram` (Data I/O with explicit `Input` / `Output` prefix & distinct colors)
    /// - If / While / DoWhile: `diamond` (Decision)
    /// - ForLoop: `hexagon` (Loop Preparation)
    /// - Call: Predefined Process rectangle with vertical left/right bars (`| fun() |`)
    /// - Comment: folded-corner dashed `note` (Annotation)
    Iso5807,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowRunTheme {
    pub symbol_style: SymbolStyle,
    pub font_name: String,
    pub node_penwidth: String,
    pub node_fontcolor: String,
    pub edge_penwidth: String,
    pub edge_color: String,
    pub arrow_size: String,
    pub start_end_node: Color,
    pub declare_node: Color,
    pub assign_node: Color,
    pub io_node: Color,
    pub output_node: Color,
    pub loop_node: Color,
    pub call_node: Color,
    pub comment_node: Color,
}

impl FlowRunTheme {
    /// Classic FlowRun.io / demo.html node palette + `Courier Prime` font
    /// (`#8de4ff` ovals, `#015692` declare/io/call, `#002a3a` assign,
    /// `#ffd166` decisions/loops, `#C0C0C0` comments, 0.5pt node stroke,
    /// 2pt `#0A1931` edges).
    pub fn classic() -> Self {
        FlowRunTheme {
            symbol_style: SymbolStyle::Classic,
            font_name: "Courier Prime".to_string(),
            node_penwidth: "0.5".to_string(),
            node_fontcolor: "white".to_string(),
            edge_penwidth: "2".to_string(),
            edge_color: "#0A1931".to_string(),
            arrow_size: "0.8".to_string(),
            start_end_node: Color::new("#8de4ff", "#00799e", "#982b13"),
            declare_node: Color::new("#015692", "#002a3a", "white"),
            assign_node: Color::new("#002a3a", "#001117", "white"),
            io_node: Color::new("#015692", "#002a3a", "white"),
            output_node: Color::new("#015692", "#002a3a", "white"),
            loop_node: Color::new("#ffd166", "#8f6400", "black"),
            call_node: Color::new("#015692", "#002a3a", "white"),
            comment_node: Color::new("#C0C0C0", "#A9A9A9", "white"),
        }
    }

    /// Standard ISO 5807 / ANSI flowchart shapes with clear color separation
    /// between Input, Output, Declare, Assign, Call, Loops, and Comments.
    pub fn iso5807() -> Self {
        FlowRunTheme {
            symbol_style: SymbolStyle::Iso5807,
            font_name: "Courier Prime".to_string(),
            node_penwidth: "0.9".to_string(),
            node_fontcolor: "white".to_string(),
            edge_penwidth: "1.8".to_string(),
            edge_color: "#0A1931".to_string(),
            arrow_size: "0.8".to_string(),
            start_end_node: Color::new("#8de4ff", "#00799e", "#982b13"),
            declare_node: Color::new("#015692", "#002a3a", "white"),
            assign_node: Color::new("#002a3a", "#001117", "white"),
            io_node: Color::new("#0277bd", "#01436d", "white"),
            output_node: Color::new("#0f766e", "#094a45", "white"),
            loop_node: Color::new("#ffd166", "#8f6400", "black"),
            call_node: Color::new("#4338ca", "#1e1b4b", "white"),
            comment_node: Color::new("#f1f5f9", "#64748b", "#334155"),
        }
    }
}

impl Default for FlowRunTheme {
    fn default() -> Self {
        FlowRunTheme {
            symbol_style: SymbolStyle::Classic,
            font_name: "Courier New".to_string(),
            node_penwidth: "1.2".to_string(),
            node_fontcolor: "#1E293B".to_string(),
            edge_penwidth: "1.35".to_string(),
            edge_color: "#475569".to_string(),
            arrow_size: "0.7".to_string(),
            start_end_node: Color::light_blue(),
            declare_node: Color::blue(),
            assign_node: Color::dark_blue(),
            io_node: Color::blue(),
            output_node: Color::blue(),
            loop_node: Color::yellow(),
            call_node: Color::blue(),
            comment_node: Color::grey(),
        }
    }
}
