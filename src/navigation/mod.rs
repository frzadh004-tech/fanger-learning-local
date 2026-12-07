#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Dashboard,
    ContinueLearning,
    Academies,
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
            Screen::ContinueLearning => "Continue Learning",
            Screen::Academies => "Explore Academies",
            Screen::Tutor => "AI Tutor",
            Screen::Labs => "Interactive Labs",
            Screen::Examinations => "Examinations",
            Screen::Statistics => "Learning Statistics",
            Screen::Settings => "Settings",
            Screen::Providers => "AI Providers",
            Screen::Help => "Help Center",
        }
    }

    pub fn shortcut(self) -> &'static str {
        match self {
            Screen::Dashboard => "D",
            Screen::ContinueLearning => "C",
            Screen::Academies => "A",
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
