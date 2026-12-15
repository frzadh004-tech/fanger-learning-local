#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Dashboard,
    ContinueLearning,
    Academies,
    LearningPlan,
    Notes,
    Reviews,
    Search,
    Tutor,
    Labs,
    Examinations,
    Statistics,
    Settings,
    Providers,
    Help,
}

impl Screen {
    pub fn title(self) -> &'static str {
        match self {
            Screen::Dashboard => "Dashboard",
            Screen::ContinueLearning => "Learning",
            Screen::Academies => "My Academies",
            Screen::LearningPlan => "What to Learn?",
            Screen::Notes => "Learning Notes",
            Screen::Reviews => "Review Center",
            Screen::Search => "Search",
            Screen::Tutor => "AI Assistant",
            Screen::Labs => "Labs (Unavailable)",
            Screen::Examinations => "Examinations",
            Screen::Statistics => "Learning Statistics",
            Screen::Settings => "Settings",
            Screen::Providers => "FANGER AI HUB",
            Screen::Help => "Help Center",
        }
    }

    pub fn shortcut(self) -> &'static str {
        match self {
            Screen::Dashboard => "D",
            Screen::ContinueLearning => "C",
            Screen::Academies => "A",
            Screen::LearningPlan => "W",
            Screen::Notes => "N",
            Screen::Reviews => "R",
            Screen::Search => "F",
            Screen::Tutor => "T",
            Screen::Labs => "L",
            Screen::Examinations => "E",
            Screen::Statistics => "S",
            Screen::Settings => "G",
            Screen::Providers => "P",
            Screen::Help => "H",
        }
    }
}
