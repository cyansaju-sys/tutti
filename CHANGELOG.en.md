# What is new

Each version has its own `## Name (x.y.z)` section (the name is optional) with sentences written for people who use the app. Tutti shows them once, the first time it opens after updating. This file is the English version of CHANGELOG.md.

## Tutti Saxofón (1.6.0)

### Tutti in Rust

- **Rewritten from scratch:** Tutti leaves Electron behind and is now a native app. Your settings are kept.
- **Updates:** when there is a new version, a button in the title bar opens its page.
- **The usual:** explorer, editor, terminals, git, MCP servers and each project's `.tutti` folder.

### Agents mode

- **Chat with Claude, Codex and Copilot** next to the editor, with permissions, questions, plans, model, effort and mode. Copilot needs its CLI signed in (`copilot login`).
- **Mentions and commands:** `@` and `#` add project context and `/` opens the agent's commands.
- **Side questions (`/btw`):** with Claude, ask something in a side panel without interrupting the reply or saving it in the conversation.
- **Images:** attach them from the **+** menu or paste them into the chat box.
- **History in the chat column:** pick up a Claude or Codex conversation where you left it.
- **Floating bar:** opens Files, Changes and the terminal, and you can move it.

### GitHub Copilot

- **Code suggestions as you type** in the editor, after signing in with your GitHub account, free plan included.
- **Usage:** what you have spent on Copilot shows next to the other agents.

### Not here yet

- Voice dictation from version 1.5 has not been brought over yet.
