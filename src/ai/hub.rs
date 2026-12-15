use super::providers::{ProviderConfig, ProviderKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessTier {
    Free,
    Paid,
    Trial,
    Local,
    Varies,
}

impl AccessTier {
    pub fn label(self) -> &'static str {
        match self {
            Self::Free => "Free tier",
            Self::Paid => "Paid",
            Self::Trial => "Trial credits",
            Self::Local => "Local inference",
            Self::Varies => "Varies by model/account",
        }
    }

    pub fn matches_filter(self, filter: MarketplaceFilter) -> bool {
        match filter {
            MarketplaceFilter::All => true,
            MarketplaceFilter::Free => matches!(self, Self::Free),
            MarketplaceFilter::Paid => matches!(self, Self::Paid),
            MarketplaceFilter::Trial => matches!(self, Self::Trial),
            MarketplaceFilter::Local => matches!(self, Self::Local),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MarketplaceFilter {
    #[default]
    All,
    Free,
    Paid,
    Trial,
    Local,
}

impl MarketplaceFilter {
    pub fn next(self) -> Self {
        match self {
            Self::All => Self::Free,
            Self::Free => Self::Paid,
            Self::Paid => Self::Trial,
            Self::Trial => Self::Local,
            Self::Local => Self::All,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Free => "Free",
            Self::Paid => "Paid",
            Self::Trial => "Trial",
            Self::Local => "Local",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ProviderListing {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub website_url: &'static str,
    pub registration_url: Option<&'static str>,
    pub api_key_url: Option<&'static str>,
    pub docs_url: Option<&'static str>,
    pub base_url: &'static str,
    pub access: AccessTier,
    pub access_notes: &'static str,
    pub protocol: &'static str,
    pub discovery: &'static str,
    pub current_adapter_support: bool,
}

impl ProviderListing {
    pub fn account_config(
        &self,
        account_id: impl Into<String>,
        account_name: impl Into<String>,
    ) -> ProviderConfig {
        let local = self.access == AccessTier::Local;
        ProviderConfig {
            id: account_id.into(),
            name: account_name.into(),
            kind: if local {
                ProviderKind::Local
            } else {
                ProviderKind::Remote
            },
            base_url: self.base_url.into(),
            model: String::new(),
            timeout_seconds: 60,
            context_length: 4096,
            max_tokens: 2048,
            available_models: Vec::new(),
            temperature: 0.7,
            top_p: 0.9,
            enabled: true,
            is_default: false,
            api_key_stored: false,
            custom_headers: Vec::new(),
            last_test: None,
            test_history: Vec::new(),
            latency_ms: None,
        }
    }
}

pub const PROVIDER_CATALOG: &[ProviderListing] = &[
    ProviderListing {
        id: "openrouter",
        name: "OpenRouter",
        description: "Unified API for models from multiple hosted providers.",
        website_url: "https://openrouter.ai/",
        registration_url: Some("https://openrouter.ai/"),
        api_key_url: Some("https://openrouter.ai/keys"),
        docs_url: Some("https://openrouter.ai/docs"),
        base_url: "https://openrouter.ai/api/v1",
        access: AccessTier::Varies,
        access_notes: "Model prices and free availability vary; review each model before use.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "google-ai-studio",
        name: "Google AI Studio / Gemini",
        description: "Gemini API with an OpenAI-compatible endpoint for supported models.",
        website_url: "https://aistudio.google.com/",
        registration_url: Some("https://aistudio.google.com/"),
        api_key_url: Some("https://aistudio.google.com/apikey"),
        docs_url: Some("https://ai.google.dev/gemini-api/docs"),
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        access: AccessTier::Varies,
        access_notes: "Limits and pricing depend on model, region, and current Google policy.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "groq",
        name: "Groq",
        description: "Hosted inference service with an OpenAI-compatible API.",
        website_url: "https://groq.com/",
        registration_url: Some("https://console.groq.com/"),
        api_key_url: Some("https://console.groq.com/keys"),
        docs_url: Some("https://console.groq.com/docs"),
        base_url: "https://api.groq.com/openai/v1",
        access: AccessTier::Free,
        access_notes: "Free developer limits are rate-limited and may change.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "nvidia-nim",
        name: "NVIDIA NIM",
        description: "Hosted NVIDIA inference endpoints and model catalog.",
        website_url: "https://build.nvidia.com/",
        registration_url: Some("https://build.nvidia.com/"),
        api_key_url: Some("https://build.nvidia.com/"),
        docs_url: Some("https://docs.api.nvidia.com/nim/reference"),
        base_url: "https://integrate.api.nvidia.com/v1",
        access: AccessTier::Trial,
        access_notes: "Availability and trial quotas depend on the selected endpoint.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "cerebras",
        name: "Cerebras",
        description: "Hosted inference API with OpenAI-compatible chat endpoints.",
        website_url: "https://www.cerebras.ai/",
        registration_url: Some("https://cloud.cerebras.ai/"),
        api_key_url: Some("https://cloud.cerebras.ai/platform/"),
        docs_url: Some("https://inference-docs.cerebras.ai/"),
        base_url: "https://api.cerebras.ai/v1",
        access: AccessTier::Free,
        access_notes: "Developer-tier limits apply; verify current account limits.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "sambanova",
        name: "SambaNova",
        description: "Hosted inference API for selected open models.",
        website_url: "https://sambanova.ai/",
        registration_url: Some("https://cloud.sambanova.ai/"),
        api_key_url: Some("https://cloud.sambanova.ai/"),
        docs_url: Some("https://docs.sambanova.ai/"),
        base_url: "https://api.sambanova.ai/v1",
        access: AccessTier::Trial,
        access_notes: "Current access and trial terms are account-dependent.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "huggingface",
        name: "Hugging Face Inference Providers",
        description: "Route requests to supported inference providers through Hugging Face.",
        website_url: "https://huggingface.co/",
        registration_url: Some("https://huggingface.co/join"),
        api_key_url: Some("https://huggingface.co/settings/tokens"),
        docs_url: Some("https://huggingface.co/docs/inference-providers"),
        base_url: "https://router.huggingface.co/v1",
        access: AccessTier::Varies,
        access_notes: "Billing and availability depend on provider and model selection.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "Provider/model catalog",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "cloudflare-workers-ai",
        name: "Cloudflare Workers AI",
        description: "Cloudflare-hosted inference for models in the Workers AI catalog.",
        website_url: "https://www.cloudflare.com/developer-platform/products/workers-ai/",
        registration_url: Some("https://dash.cloudflare.com/sign-up"),
        api_key_url: Some("https://dash.cloudflare.com/profile/api-tokens"),
        docs_url: Some("https://developers.cloudflare.com/workers-ai/"),
        base_url: "https://api.cloudflare.com/client/v4/accounts/ACCOUNT_ID/ai/v1",
        access: AccessTier::Varies,
        access_notes: "Account ID, token scope, and plan affect endpoint access and limits.",
        protocol: "OpenAI-compatible endpoint (account configuration required)",
        discovery: "Account-scoped model catalog",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "mistral",
        name: "Mistral AI",
        description: "Mistral hosted models and chat completion API.",
        website_url: "https://mistral.ai/",
        registration_url: Some("https://console.mistral.ai/"),
        api_key_url: Some("https://console.mistral.ai/api-keys/"),
        docs_url: Some("https://docs.mistral.ai/"),
        base_url: "https://api.mistral.ai/v1",
        access: AccessTier::Varies,
        access_notes: "Plan, model, and region determine pricing and availability.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "deepseek",
        name: "DeepSeek",
        description: "Hosted DeepSeek models through an OpenAI-compatible API.",
        website_url: "https://www.deepseek.com/",
        registration_url: Some("https://platform.deepseek.com/"),
        api_key_url: Some("https://platform.deepseek.com/api_keys"),
        docs_url: Some("https://api-docs.deepseek.com/"),
        base_url: "https://api.deepseek.com",
        access: AccessTier::Paid,
        access_notes: "Consult current pricing and service limits before use.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "together",
        name: "Together AI",
        description: "Hosted inference for open models and fine-tuning workflows.",
        website_url: "https://www.together.ai/",
        registration_url: Some("https://api.together.ai/signin"),
        api_key_url: Some("https://api.together.ai/settings/api-keys"),
        docs_url: Some("https://docs.together.ai/"),
        base_url: "https://api.together.xyz/v1",
        access: AccessTier::Trial,
        access_notes: "Promotional credits and billing terms may change.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "fireworks",
        name: "Fireworks AI",
        description: "Hosted open-model inference and model deployment.",
        website_url: "https://fireworks.ai/",
        registration_url: Some("https://fireworks.ai/"),
        api_key_url: Some("https://fireworks.ai/account/api-keys"),
        docs_url: Some("https://docs.fireworks.ai/"),
        base_url: "https://api.fireworks.ai/inference/v1",
        access: AccessTier::Trial,
        access_notes: "Trial credits, if offered, are subject to account terms.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "deepinfra",
        name: "DeepInfra",
        description: "Hosted inference API for open-source models.",
        website_url: "https://deepinfra.com/",
        registration_url: Some("https://deepinfra.com/login"),
        api_key_url: Some("https://deepinfra.com/dash/api_keys"),
        docs_url: Some("https://deepinfra.com/docs"),
        base_url: "https://api.deepinfra.com/v1/openai",
        access: AccessTier::Varies,
        access_notes: "Model pricing and any promotional credits are provider-defined.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "siliconflow",
        name: "SiliconFlow",
        description: "Hosted inference endpoints for a catalog of open models.",
        website_url: "https://siliconflow.com/",
        registration_url: Some("https://cloud.siliconflow.cn/"),
        api_key_url: Some("https://cloud.siliconflow.cn/account/ak"),
        docs_url: Some("https://docs.siliconflow.cn/"),
        base_url: "https://api.siliconflow.com/v1",
        access: AccessTier::Varies,
        access_notes: "Model availability and prices vary by region and account.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "chutes",
        name: "Chutes",
        description: "Decentralized inference endpoints for supported models.",
        website_url: "https://chutes.ai/",
        registration_url: Some("https://chutes.ai/"),
        api_key_url: Some("https://chutes.ai/app"),
        docs_url: Some("https://docs.chutes.ai/"),
        base_url: "https://llm.chutes.ai/v1",
        access: AccessTier::Varies,
        access_notes: "Model-specific pricing and availability may differ.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "Provider model catalog",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "featherless",
        name: "Featherless AI",
        description: "Hosted inference for community and open models.",
        website_url: "https://featherless.ai/",
        registration_url: Some("https://featherless.ai/"),
        api_key_url: Some("https://featherless.ai/account"),
        docs_url: Some("https://docs.featherless.ai/"),
        base_url: "https://api.featherless.ai/v1",
        access: AccessTier::Varies,
        access_notes: "Check current account and model pricing before sending requests.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "Provider model catalog",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "novita",
        name: "Novita AI",
        description: "Hosted inference for selected language and image models.",
        website_url: "https://novita.ai/",
        registration_url: Some("https://novita.ai/"),
        api_key_url: Some("https://novita.ai/settings/key-management"),
        docs_url: Some("https://novita.ai/docs"),
        base_url: "https://api.novita.ai/v3/openai",
        access: AccessTier::Varies,
        access_notes: "Pricing, availability, and credits vary by model and account.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "Provider model catalog",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "nebius",
        name: "Nebius AI Studio",
        description: "Hosted inference for open models through an OpenAI-compatible API.",
        website_url: "https://nebius.com/ai-studio",
        registration_url: Some("https://studio.nebius.ai/"),
        api_key_url: Some("https://studio.nebius.ai/settings"),
        docs_url: Some("https://docs.nebius.com/"),
        base_url: "https://api.studio.nebius.ai/v1",
        access: AccessTier::Varies,
        access_notes: "Plan and model determine cost and availability.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "zai",
        name: "Z.ai",
        description: "GLM model API with OpenAI-compatible chat endpoints.",
        website_url: "https://z.ai/",
        registration_url: Some("https://open.bigmodel.cn/"),
        api_key_url: Some("https://open.bigmodel.cn/usercenter/apikeys"),
        docs_url: Some("https://docs.bigmodel.cn/"),
        base_url: "https://open.bigmodel.cn/api/paas/v4",
        access: AccessTier::Varies,
        access_notes: "Account, model, and region-specific terms apply.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "minimax",
        name: "MiniMax",
        description: "Hosted MiniMax models with an OpenAI-compatible API option.",
        website_url: "https://www.minimax.io/",
        registration_url: Some("https://platform.minimaxi.com/"),
        api_key_url: Some(
            "https://platform.minimaxi.com/user-center/basic-information/interface-key",
        ),
        docs_url: Some("https://platform.minimaxi.com/document/"),
        base_url: "https://api.minimax.io/v1",
        access: AccessTier::Varies,
        access_notes: "Availability and pricing depend on account and model.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "Provider model catalog",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "moonshot",
        name: "Moonshot / Kimi",
        description: "Kimi hosted models through Moonshot's compatible API.",
        website_url: "https://www.moonshot.ai/",
        registration_url: Some("https://platform.moonshot.ai/"),
        api_key_url: Some("https://platform.moonshot.ai/console/api-keys"),
        docs_url: Some("https://platform.moonshot.ai/docs"),
        base_url: "https://api.moonshot.ai/v1",
        access: AccessTier::Varies,
        access_notes: "Service availability, model pricing, and limits may vary by region.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "vercel-ai-gateway",
        name: "Vercel AI Gateway",
        description: "Unified gateway for supported model providers.",
        website_url: "https://vercel.com/ai-gateway",
        registration_url: Some("https://vercel.com/signup"),
        api_key_url: Some("https://vercel.com/account/tokens"),
        docs_url: Some("https://vercel.com/docs/ai-gateway"),
        base_url: "https://ai-gateway.vercel.sh/v1",
        access: AccessTier::Varies,
        access_notes: "Gateway billing and upstream provider terms apply.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "Gateway model catalog",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "kilo",
        name: "Kilo",
        description: "Model gateway and coding-agent platform.",
        website_url: "https://kilo.ai/",
        registration_url: Some("https://app.kilo.ai/"),
        api_key_url: Some("https://app.kilo.ai/"),
        docs_url: Some("https://kilo.ai/docs"),
        base_url: "https://api.kilo.ai/api/gateway",
        access: AccessTier::Varies,
        access_notes: "Model routing, prices, and account eligibility vary.",
        protocol: "Gateway protocol may vary by endpoint",
        discovery: "Gateway catalog",
        current_adapter_support: false,
    },
    ProviderListing {
        id: "tokenrouter",
        name: "TokenRouter",
        description: "Requested catalog entry; official identity and endpoint have not been verified.",
        website_url: "",
        registration_url: None,
        api_key_url: None,
        docs_url: None,
        base_url: "",
        access: AccessTier::Varies,
        access_notes: "Confirm the operator, endpoint, terms, and model costs before connecting.",
        protocol: "Not verified",
        discovery: "Not verified",
        current_adapter_support: false,
    },
    ProviderListing {
        id: "nararoute",
        name: "NaraRoute",
        description: "Requested catalog entry; official identity and endpoint have not been verified.",
        website_url: "",
        registration_url: None,
        api_key_url: None,
        docs_url: None,
        base_url: "",
        access: AccessTier::Varies,
        access_notes: "Confirm the operator, endpoint, terms, and model costs before connecting.",
        protocol: "Not verified",
        discovery: "Not verified",
        current_adapter_support: false,
    },
    ProviderListing {
        id: "ollama",
        name: "Ollama",
        description: "Run supported language models locally with Ollama.",
        website_url: "https://ollama.com/",
        registration_url: None,
        api_key_url: None,
        docs_url: Some("https://github.com/ollama/ollama/blob/main/docs/api.md"),
        base_url: "http://localhost:11434/v1",
        access: AccessTier::Local,
        access_notes: "Requires a running local Ollama service and downloaded model.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "lm-studio",
        name: "LM Studio",
        description: "Run local models through LM Studio's OpenAI-compatible server.",
        website_url: "https://lmstudio.ai/",
        registration_url: None,
        api_key_url: None,
        docs_url: Some("https://lmstudio.ai/docs/app/api/endpoints/openai"),
        base_url: "http://localhost:1234/v1",
        access: AccessTier::Local,
        access_notes: "Requires the LM Studio local server and a loaded model.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
    ProviderListing {
        id: "llama-cpp",
        name: "llama.cpp server",
        description: "Local inference using the llama.cpp OpenAI-compatible server.",
        website_url: "https://github.com/ggml-org/llama.cpp",
        registration_url: None,
        api_key_url: None,
        docs_url: Some("https://github.com/ggml-org/llama.cpp/tree/master/examples/server"),
        base_url: "http://localhost:8080/v1",
        access: AccessTier::Local,
        access_notes: "Requires a running local llama.cpp server and model.",
        protocol: "OpenAI-compatible Chat Completions",
        discovery: "GET /models",
        current_adapter_support: true,
    },
];

pub fn filtered_catalog(query: &str, filter: MarketplaceFilter) -> Vec<&'static ProviderListing> {
    let query = query.trim().to_lowercase();
    PROVIDER_CATALOG
        .iter()
        .filter(|provider| {
            provider.access.matches_filter(filter)
                && (query.is_empty()
                    || provider.name.to_lowercase().contains(&query)
                    || provider.description.to_lowercase().contains(&query))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_unique_ids_and_official_https_websites() {
        let mut ids = std::collections::HashSet::new();
        for provider in PROVIDER_CATALOG {
            assert!(ids.insert(provider.id));
            assert!(
                provider.website_url.is_empty() || provider.website_url.starts_with("https://")
            );
            for url in [
                provider.registration_url,
                provider.api_key_url,
                provider.docs_url,
            ]
            .into_iter()
            .flatten()
            {
                assert!(url.starts_with("https://"));
            }
        }
    }

    #[test]
    fn marketplace_search_and_filters_return_only_matching_entries() {
        assert_eq!(
            filtered_catalog("groq", MarketplaceFilter::All)[0].id,
            "groq"
        );
        assert!(
            filtered_catalog("", MarketplaceFilter::Local)
                .iter()
                .all(|provider| provider.access == AccessTier::Local)
        );
        assert!(
            filtered_catalog("", MarketplaceFilter::Free)
                .iter()
                .all(|provider| provider.access == AccessTier::Free)
        );
        assert!(filtered_catalog("does-not-exist", MarketplaceFilter::All).is_empty());
    }

    #[test]
    fn catalog_listing_creates_an_independent_account_profile() {
        let listing = PROVIDER_CATALOG
            .iter()
            .find(|provider| provider.id == "openrouter")
            .unwrap();
        let profile = listing.account_config("openrouter-test-account", "OpenRouter Test");
        assert_eq!(profile.id, "openrouter-test-account");
        assert_eq!(profile.name, "OpenRouter Test");
        assert_eq!(profile.base_url, listing.base_url);
        assert!(!profile.api_key_stored);
        assert!(!profile.is_default);
    }
}
