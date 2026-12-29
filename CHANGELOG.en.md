# What is new

Each version has its own `## Name editions (x.y.z)` section (the name is optional) with sentences written for people who use the app. Tutti shows them once, the first time it opens after updating. This file is the English version of CHANGELOG.md.

## Tutti Saxofón (1.6.10)

### Chat mode

- **Pinned and Recents:** the chat column splits conversations into two collapsible groups. You can pin open ones too (right-click → «Pin»), «Recents» shows the first ones with «View all», and a new chat does not show up until you send it something. Each session carries its agent's logo.
- **The open file goes with your message:** you no longer need to select lines; the file you are viewing is attached, and you can send it without typing anything or remove it with the ×.
- **Model picker:** it opens as a dialog with search and marks the model in use. In Tutti Code it groups by provider and includes the recently used ones.
- **See images full size:** click an attached image, before or after sending it.

### Agents and sessions

- **More history:** sessions from Antigravity, Copilot CLI and Kiro show up too, and resume in a terminal. Antigravity and Copilot ones cannot be deleted from Tutti.
- **Antigravity:** it is now among the agents Tutti recognizes.
- **Account in «Usage»:** you can see which account you are signed in with for each agent.
- **Adjustable height:** drag the line between «Usage» and the history, or between the explorer and the roles; double-click to reset it.

### Terminals

- **History restored:** reopening a project brings its terminals back with what was in them and, on Linux, in the same folder.
- **Mouse in programs:** OpenCode, vim and others respond to clicks and drags; hold Shift to select text as usual. What they copy reaches your clipboard.
- **More keyboard shortcuts:** Alt+letter, Ctrl+Backspace and arrows with Ctrl, Alt or Shift now work. In agents, Shift+Enter inserts a line break.

### Git

- **Publish branch:** a new branch is uploaded to the remote with one button.
- **Uncommitted changes in the graph:** the small graph shows them in their own row, joined to the commit you are on.
- **Clearer branches and tags:** each label has its icon and the color of its line in the graph.

### Window and settings

- **Window title:** it shows the file or conversation and the project, so you can tell it apart in the taskbar.
- **Own icon:** the window and the installer use the Tutti logo.
- **GitHub Copilot:** it is now set up inside the editor settings.
- **New license:** Tutti moves from MIT to Apache 2.0.

## Tutti Saxofón (1.6.9)

### Chat mode

- **Automations:** a new tab with tasks Tutti launches by itself with the agent you choose, by hand, every day or one weekday at a time. Create them with a form, by chatting with an agent, from three templates or by importing an `.automation.md` file; they live in the project's Tutti folder. The tab takes the full width and the chat comes back when one is launched.
- **`/mcp` command:** a dialog with the MCP servers and their status (connected, failed, connecting…). In Tutti Code, picking one connects or disconnects it; in the other agents it restarts it.
- **MCP in Tutti Code:** it now sees the servers from `.mcp.json` and from `~/.claude.json`, both in the chat and when opened in a terminal.
- **Revamped chat column:** «Automations» and «Customizations» rows, a «Sessions» header with an open-only filter, search and a «⋯» menu, the collapsible «Chats» group with its «+» and a «Done» group for finished sessions (right-click a session → «Mark as done»).
- **New session:** the button has a border and shows its shortcut, and `Ctrl+N` starts a new session with the current agent.
- **@ mentions:** the list now includes the project's folders too.
- **Customizations redesigned:** each section shows how many items it has and its content sits in a bordered panel. The sections left the chat column and open from «Customizations».

### Terminals

- **Steady selection:** when scrolling through the history, the selected text stays where it was.

## Tutti Saxofón (1.6.8)

### Chat mode

- **Subagents bar:** when subagents are used, a collapsible bar above the text box shows what each one is doing; clicking one expands its details in the conversation.
- **New session in one click:** the button starts a session with the current agent; the arrow next to it lets you choose another.
- **Working indicator:** three animated dots replace the spinning circle.
- **Cleaner chat list:** the active conversation no longer has the colored bar on its edge.

## Tutti Saxofón (1.6.7)

### Chat mode

- **Mods:** scripts in the mods folders can react when a message is sent and when the reply finishes, and can change the message before it goes out.
- **Conversation usage:** a new command shows what has been spent: cost, input and output tokens and the percentage read from the cache.

### Terminals

- **Split view:** the new "Split terminal" button opens another terminal next to the active one so you see both at once; drag the edge between them to share the width.
- **Link hint:** hovering a link shows its address and "Ctrl+click to open".

### Git

- **Changes counter:** the sidebar shows a badge with how many changes the repository has.

### Installation

- **Installer without limits:** the Linux `install.sh` no longer queries the GitHub API, so it does not fail with a 403 error when your connection has made too many requests.

## Tutti Saxofón (1.6.6)

### Terminals

- **Select while scrolling:** when you drag to select and move the pointer past the bottom or the top, the history scrolls by itself.
- **Links:** hovering an `http` or `https` link underlines it, and Ctrl+click opens it in the browser.
- **Truly maximized:** the maximized terminal panel fills the whole space, with no piece of the editor left.

### Git

- **Stage by hunk:** in a file comparison, each block of changes has its own buttons: Stage and Discard when it is unstaged, Unstage when it is already staged.
- **File history:** a new clock in the editor bar (and "File history" in the explorer menu) lists the commits that touched the file, with a filter by message, author or hash, and Soft, Hard, Tag and Branch buttons on each commit. Clicking the row opens what it changed.

### Editor

- **Maximize button:** it only shows in chat mode, and both it and the terminal panel one use a four-corner icon so they are not mistaken for the window ones.

## Tutti Saxofón (1.6.5)

### Chat mode

- **New name and menu:** "Agent mode" is now "Chat mode" and is turned on from the welcome screen. Tutti always starts in normal mode.
- **Back to normal:** the chat floating toolbar has a button, next to the terminal one, to go back to normal mode.
- **Everything reaches the chat:** files, selection, hook prompts and Tutti `ask` requests are sent to the chat when you are in chat mode.
- **Message history:** ↑ and ↓ in the field bring back the messages you already sent.
- **Fuller #:** it lists every group at the start and offers "Create" for specs, docs and steering that do not exist yet.
- **Create with #:** what you pick as "Create" (spec, doc or steering) is created when the message is sent and the agent fills it in without duplicating it. `#steering` now recognizes files that already exist.
- **Resources folder:** if the project has `.agents`, resources are saved there; otherwise in `.tutti`.
- **Cleaner #file and #dir:** they no longer list `.tutti` or `.agents`.
- **Suggestion list:** it is bigger and the selected row always stays visible while navigating.
- **Sessions column:** new look, with Settings pinned at the very bottom and the "Resources" section renamed.

### Editor

- **Settings now work:** font size, line numbers, word wrap, auto-save and format on save can be changed in Settings → Editor, as can agent notes.
- **Line shortcuts:** Tab and Shift+Tab, Alt+↑/↓ to move, Shift+Alt+↑/↓ to duplicate, Ctrl+Shift+K to delete, Ctrl+Enter to open a line and Ctrl+/ to comment.
- **Brackets and quotes:** they close on their own and the matching one is highlighted.
- **Page Up and Page Down:** they work, and scrolling with keyboard or mouse is smoother, with no bounce at the bottom.
- **Line numbers:** they line up with wrapped lines and take less space.

### Terminals

- **Scrollbar:** it can be dragged, and the wheel is finer.
- **Full-screen apps:** the wheel is sent as mouse or arrow keys, and Shift+Page Up / Page Down browses the history.

### History

- **OpenCode:** OpenCode sessions, from the terminal or from Tutti, show up in the history and can be resumed and deleted.

### Git

- **Commit message:** Claude reuses a single session per project instead of opening a new one each time.

### Windows

- **Empty new window:** if another window is already open, the new one starts without a project.

### Light mode

- **Better contrast:** selection, links, warnings, the git graph and autocomplete colors look better with the light theme.

## Tutti Saxofón (1.6.4)

### Chat

- **Time on your messages:** each message you send shows its time above it, and it is remembered when you resume the session (sessions from before this version do not show it).
- **Pick the agent from a list:** the agent at the top of the chat opens a list with all of them, with their logo and a mark on the one you use.
- **/ button:** opens the command list without typing anything in the field.
- **Tidier buttons:** the text field and the + and / buttons are the same size and color.

### Explorer

- **Enter opens and types:** when you open a file with Enter, the cursor goes straight to the editor.

### Git

- **Commit message:** while it is being written, a loading arc spins around the star.

### Title bar

- **Update button:** with less rounded corners.

## Tutti Saxofón (1.6.3)

### Tutti Code

- **New agent in the chat:** Tutti Code is powered by OpenCode and is the one the chat starts with. It needs OpenCode 2 installed.
- **Connect your provider:** type /connect to add an account or a key without leaving the chat, and /models to pick a model with search.
- **Its commands:** it also has /compact to summarize the conversation, and /undo and /redo (files included, if the project uses git).
- **Your project:** it gets the MCP servers in .mcp.json, follows the permissions in .tutti/settings.json and attaches the files you name with @.

### Chat and terminals

- **Highlighted mentions:** @ and # references stand out while typing, in messages and in agent panels.

### Terminals

- **When switching projects:** a screen with the logo shows the one being opened; open terminals and agents are closed, and whatever they were running is ended. Closing a terminal also ends what it started.

### Title bar

- **Previous and next project:** the < and > buttons next to the project name switch between the ones you have opened, including earlier sessions.

## Tutti Saxofón (1.6.2)

### Chat

- **Claude suggestions:** after each reply, the input proposes your next message; press Tab to use it. It costs one extra model call and can be turned off in the editor settings.

### Editor

- **Indentation on Enter:** the new line follows the previous one and gains a level when you open a block.
- **JSON:** the familiar colors are back, with keys in blue, strings in green and numbers in orange.
- **Suggestions while typing:** the list has a new look, with an icon on each option.
- **Right click:** it no longer drops your selected text.

### Git

- **Switch branches:** double click its label in the graph.
- **Cleaner:** the list of changes no longer shows a scroll bar.

### General

- **Menu key:** the one on your keyboard opens the context menu in the editor, the terminal and the explorer.
- **Check for updates:** a new option in the gear menu to check right away.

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
