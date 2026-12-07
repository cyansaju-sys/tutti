# What is new

Each version has its own `## Name editions (x.y.z)` section (the name is optional) with sentences written for people who use the app. Tutti shows them once, the first time it opens after updating. This file is the English version of CHANGELOG.md.

## Tutti Saxofón (1.6.1)

### Voice dictation

- **Microphone in the chat:** dictate your message and the text appears at each pause. It runs on your computer, without sending your voice to any server. The first time it downloads the speech model (about 150 MB).
- **Language:** switch between Spanish and English with the selector next to the microphone.

### Chat

- **Sent images:** they show as chips with their name and size above the message.
- **More compact box:** it starts with one line, grows up to three and then scrolls. A line separates it from the buttons below and from attached images.
- **Clear history** from the chats column (pinned and open chats are kept, and it asks for confirmation).

### Explorer and editor

- **Nested paths:** when creating a file or folder you can type `a/b/c.txt` and the missing folders are created. The name field now appears inside the chosen folder.
- **Expand the editor:** a button in the tab row hides the chat so the code takes the whole area.
- **Cleaner:** the editor no longer shows scroll bars and the minimap is narrower.
- **Open file:** a button next to the search box clears the recent list.

## Tutti Saxofón (1.6.0)

### Tutti in Rust

- **Rewritten from scratch:** Tutti leaves Electron behind and is now a native app. Your settings are kept.
- **Updates:** when there is a new version, a button appears in the title bar. As an AppImage or installed on Windows it is downloaded, verified and the app restarts by itself; otherwise the release page opens.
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

### Before you update

- **The chat needs the CLIs installed:** this version no longer ships Claude or Codex inside; it uses the ones on your computer.

### Not here yet

- Voice dictation from version 1.5 has not been brought over yet.
