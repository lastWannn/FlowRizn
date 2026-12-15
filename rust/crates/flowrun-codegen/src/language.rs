//! The languages the editor can generate, ported from `codegen/Language.scala`.
//!
//! `name` is what `.flowrun`'s `config.lang` stores; `prism` is the
//! highlight.js/Prism grammar the code panel uses.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    Java,
    Javascript,
    Python,
    Scala,
    CSharp,
    CPlusPlus,
    C,
    Kotlin,
    Php,
    Swift,
    Ruby,
    /// Upstream keeps `golang` and `nodejs` out of the editor's list; they are
    /// generated on request and are not offered by `Language.values`.
    Golang,
    NodeJs,
}

impl Language {
    /// Editor order, matching `Language.values`.
    pub const EDITOR: &'static [Language] = &[
        Language::Java,
        Language::Javascript,
        Language::Python,
        Language::Scala,
        Language::CSharp,
        Language::CPlusPlus,
        Language::C,
        Language::Kotlin,
        Language::Php,
        Language::Swift,
        Language::Ruby,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Language::Java => "java",
            Language::Javascript => "javascript",
            Language::Python => "python",
            Language::Scala => "scala",
            Language::CSharp => "c#",
            Language::CPlusPlus => "c++",
            Language::C => "c",
            Language::Kotlin => "kotlin",
            Language::Php => "php",
            Language::Swift => "swift",
            Language::Ruby => "ruby",
            Language::Golang => "golang",
            Language::NodeJs => "nodejs",
        }
    }

    pub fn prism(self) -> &'static str {
        match self {
            Language::Java => "java",
            Language::Javascript | Language::NodeJs => "javascript",
            Language::Python => "python",
            Language::Scala => "scala",
            Language::CSharp => "csharp",
            Language::CPlusPlus => "cpp",
            Language::C => "c",
            Language::Kotlin => "kotlin",
            Language::Php => "php",
            Language::Swift => "swift",
            Language::Ruby => "ruby",
            Language::Golang => "golang",
        }
    }

    /// `Language.values.find(_.name == lang)`.
    pub fn from_name(name: &str) -> Option<Language> {
        Self::EDITOR.iter().copied().find(|l| l.name() == name)
    }
}
