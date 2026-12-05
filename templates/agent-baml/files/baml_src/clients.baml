// The model behind every function in agent.baml. Swap the provider here, or
// override it at runtime with AGENT_MODEL=provider/model (see config.py).
retry_policy Standard {
  max_retries 3
  strategy {
    type exponential_backoff
  }
}

client<llm> Main {
  provider anthropic
  retry_policy Standard
  options {
    model "claude-opus-5-5"
    api_key env.ANTHROPIC_API_KEY
    max_tokens 16000
  }
}
