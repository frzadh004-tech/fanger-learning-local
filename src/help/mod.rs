#[derive(Clone)]
pub struct Article {
    pub category: &'static str,
    pub title: &'static str,
    pub body: &'static str,
}

pub fn articles() -> Vec<Article> {
    vec![
        Article {
            category: "Getting Started",
            title: "Introduction",
            body: "Fanger Academy is a local-first terminal learning university. Use the sidebar or shortcuts to navigate. Press Ctrl+K for the command palette and ? for this help system.",
        },
        Article {
            category: "Getting Started",
            title: "Navigation basics",
            body: "Use arrow keys to move through lists, Enter to select, and Escape to go back. All major navigation items can also be clicked. Mouse wheels scroll the active panel.",
        },
        Article {
            category: "Learning System",
            title: "Academies and courses",
            body: "The Academies screen reads the SQLite catalog. Enter opens the selected academy, course, module, chapter, or lesson; Escape returns. Press N to create and U to update at the current level. Ctrl+F searches the current list. X requests academy deletion and requires Y confirmation; academies with learning records cannot be deleted.",
        },
        Article {
            category: "Learning System",
            title: "Generate a course plan",
            body: "Press W, enter a topic, select Persian (default) or English and a difficulty with Tab/Space, then press Enter. Review the complete preview: A/Enter approves and saves transactionally, R regenerates without duplicates, and D/Esc discards without saving. Malformed or incomplete AI output is reported.",
        },
        Article {
            category: "Learning System",
            title: "Generate lesson content",
            body: "Open a lesson and press G to generate detailed structured sections. The result is stored separately as a draft, not accepted content. Select a draft and press Enter to accept it; use X and confirm to discard a section, or Shift+R to regenerate unapproved drafts. Existing accepted sections are protected. The AI does not execute code or provide interactive labs.",
        },
        Article {
            category: "AI Assistant",
            title: "Study with academic context",
            body: "Open a lesson and press T to ask about it. The tutor prompt includes that lesson's academy/course location, objectives, available sections, actual progress, assessment attempts, and review history when present. It follows the course language, prefers guided hints before full solutions, and never claims it executed code. Unrelated notes are not sent automatically.",
        },
        Article {
            category: "AI Assistant",
            title: "Create a provider",
            body: "Open FANGER AI HUB with P (or Alt+P in Tutor). Press M for Marketplace, search with /, and press A to start connecting a supported catalog entry. In My Providers, choose A to enter a custom profile or E to edit one. Configure a name, Local or Remote type, base URL, model ID, limits, and timeout. API keys are masked and saved in the system keyring.",
        },
        Article {
            category: "AI Assistant",
            title: "Configure llama.cpp",
            body: "For llama.cpp server, use http://127.0.0.1:8080/v1 as the base URL and enter the server model identifier. Provider testing performs explicit model-discovery and chat-completion checks.",
        },
        Article {
            category: "AI Assistant",
            title: "Configure Ollama",
            body: "When your installed Ollama version exposes OpenAI compatibility, use http://127.0.0.1:11434/v1 and enter the exact installed model identifier.",
        },
        Article {
            category: "AI Assistant",
            title: "Add a local model",
            body: "Open FANGER AI HUB → Marketplace, choose Ollama or llama.cpp, and press A. Enter the exact model identifier shown by your local server. Example endpoints: http://127.0.0.1:8080/v1 for llama.cpp and http://127.0.0.1:11434/v1 for compatible Ollama versions.",
        },
        Article {
            category: "AI Assistant",
            title: "Configure a remote provider",
            body: "Choose Remote, enter an OpenAI-compatible base URL and model, then save. Use Test Connection before selecting it as default. API keys are stored in the system keyring when available.",
        },
        Article {
            category: "AI Assistant",
            title: "Live streaming and chat actions",
            body: "The Tutor sends real chat-completion requests and displays SSE text as network chunks arrive. Shift+Enter inserts a newline. Enter sends. Esc requests stop. Alt+Y copies the last response, Alt+U retries, Alt+D deletes the last message, Alt+R renames a conversation, and Alt+X confirms deletion.",
        },
        Article {
            category: "AI Assistant",
            title: "Troubleshoot connection errors",
            body: "Invalid URL means the address is malformed. Missing model means no model identifier was entered. 401 or 403 indicates authentication failure. 404 means the endpoint or /models route is unavailable. Timeouts indicate an unreachable or overloaded server.",
        },
        Article {
            category: "Practical Laboratories",
            title: "Labs availability",
            body: "Interactive labs are not implemented yet. The Labs screen does not execute code or shell commands. Use lessons and assessments for the currently supported learning workflows.",
        },
        Article {
            category: "Knowledge Library",
            title: "Offline knowledge",
            body: "The knowledge library is planned for Markdown, text, PDFs, personal notes, SQLite full-text search, and source references. It remains usable without imported documents.",
        },
        Article {
            category: "Settings",
            title: "Appearance and input",
            body: "Settings include display name, compact layout, mouse support, bracketed paste, AI providers and models, conversation history limit, and shortcuts. Theme switching is not currently available. Press S to save setting changes.",
        },
        Article {
            category: "Troubleshooting",
            title: "Terminal compatibility",
            body: "Fanger Academy requires a terminal with alternate-screen support. In compact terminals the sidebar and context panel hide automatically. Mouse support depends on terminal and Crossterm support.",
        },
    ]
}

pub fn search(query: &str) -> Vec<Article> {
    let query = query.to_lowercase();
    articles()
        .into_iter()
        .filter(|a| {
            query.is_empty()
                || format!("{} {} {}", a.category, a.title, a.body)
                    .to_lowercase()
                    .contains(&query)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_search_is_case_insensitive() {
        let results = search("LLAMA");
        assert!(
            results
                .iter()
                .any(|article| article.title.contains("local model")
                    || article.body.contains("llama.cpp"))
        );
    }

    #[test]
    fn help_navigation_has_articles() {
        assert!(articles().len() >= 10);
    }
}
