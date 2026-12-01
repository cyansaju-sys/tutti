# What is new

Each version has its own `## x.y.z` section with sentences written for people who use the app. Tutti shows them once, the first time it opens after updating. This file is the English version of CHANGELOG.md.

## 1.5.12

### Changes

- **Queued messages:** you can type and send while the chat is replying. The message waits in a box above the input (with an X to remove it) and is sent by itself when the reply finishes; if there are several, they are joined into one.
- **New start screen:** the welcome screen follows VS Code's style: **Start** with **Open in Agents mode** and **Open another project…**, recent projects, terminal agents and shortcuts, all centered.
- **Agents mode button:** the Tutti logo in the title bar, before **File**, turns Agents mode on or off. It is no longer in the editor settings.
- **Tutti tab in normal mode:** what you ask an agent for (specs, hooks, skills, steering, roles, roadmap, AGENTS.md…) opens in a terminal instead of forcing Agents mode.
- **`.agents` folder:** if the project already uses `.agents`, agents write there and no longer also create a duplicate `.tutti`.
- **`.md` header:** the header fields (`name`, `description`…) show as a key/value card instead of pills.
- **Codex:** the **max** reasoning level is sent as is, and the Claude and Codex libraries were updated.

## 1.5.11

### Changes

- **Chats in parallel:** several conversations can reply at the same time. You can switch conversations or open a new one while another keeps working; the ones replying in the background have a blinking icon, and when you go back to them you see everything they did, with their pending permissions and questions. Closing one that is replying with its X stops the reply.
- **History in the chats column:** below the open conversations you get the saved ones for this project, in the same list and with how long ago they were. Clicking one picks it up where you left it. Its **⋯** menu has **Resume**, **Pin**, **Rename** and **Delete**.
- **Chats column on its own:** it sits in its own card, the full height of the window (next to the terminal too), and you can change its width by dragging its edge.
- **Steadier Agents mode:** the view no longer goes away when you open a file (it opens to the right of the chat), when you split the chat or with **Ctrl+W**. When split, the second column shows the same greeting and, since it is narrower, the Vibe and Spec cards come without their explanation.
- **Floating bar:** it now covers the whole chat area, has a new capsule look and can be moved by dragging its handle (it remembers where you leave it). It no longer has a button to close the chat.
- **Above the chat box:** you switch the agent with one click (Claude ↔ Codex), and next to it you see the project and its branch.
- **The chat is only for Agents mode:** normal mode is now for terminal agents. There is no chat panel or chat button there, and code you send from the editor goes to the terminal agent. Anything that needs the chat (like asking from the Tutti tab) switches to Agents mode.
- **Normal mode start screen:** installed agents open with one click, there is a button to **run the project roles**, and the **Resume** section lists the latest sessions to open in their terminal.
- **Agent tabs:** they show a green dot while the agent is working and how long it has been open. When you open a second agent, the view splits by itself so you see both.
- **Redesigned tabs:** the chat, editor, agent and side panel tabs sit in a track, with the active one highlighted in the accent colour.
- **Redesigned Changes:** the branch sits at the top in a card, the commit message and its button share a box, and each file shows its status (M, A, D…) in a coloured tag.
- **Compact folders:** in the explorer, a folder that only holds another folder shows on one row (`articles / maintenance`). The folder you are on is underlined, **← →** move between them and right-clicking each name opens its menu. When you create something inside one of them, the row splits so you see where the new item goes.

## 1.5.10

### Changes

- **Agents mode:** the "Take the full width" setting is now called **Agents mode** and changes how the chat looks. On the left are your chats, with **New session**, and the project **Customizations** (Agents, MCP servers, Skills, Hooks, Steering and Specs, each with its count), plus **See more** and **Settings**. In the middle, when the chat is empty, the box sits in the center with a greeting. On the right, the panel opens on **Files**, with tabs for **Changes** and a **+** for the other views. A small floating bar gives quick access to Files, Changes, the terminal, splitting the chat and closing it.
- **Agent customizations:** clicking an item under Customizations opens a dialog with every section on the left and the chosen one on the right, with a note on what it is for. It includes the project roles (Agents), Powers, Hooks, Roadmap, Documentation and the instructions for agents.
- **Redesigned MCP servers:** they are grouped by where they are saved (shared, this project or all projects). Each one shows its file, a **Test** button with its result, a switch to turn it on or off and a menu with Details, Edit and Remove.
- **Voice dictation:** the microphone in the chat box turns your voice into text inside the app, without sending the audio to the internet. While you speak, each time you pause it types what you said. The **ES / EN** button picks the language. The first time, it downloads the speech model (about 130 MB).
- **Side questions (`/btw`) in their own panel:** they open in a column next to the chat, with their thread of questions and answers and their own box to keep asking. The bin clears the thread and the X hides it.
- **Esc stops the reply** in the chat, just like the stop button. The button now says so: **Stop (Esc)**.
- **Changes with nothing pending:** instead of a lone line, a notice shows links to **Open files** and **Search in files**.
- **Fix:** in large projects with the Git tab open, the window could stay black on startup. That no longer happens, and if a view ever fails, only that view shows a notice with **Retry** while the rest of the app keeps working.

## 1.5.9

### Changes

- **Chats are no longer picked up when opening a project:** Claude and Codex chats start empty each time, so the app starts faster and no longer saves conversations in the background. Terminals, the bottom panel and open files still come back.

## 1.5.8

### Changes

- **Faster startup, no blank screen:** the app loads settings, open files, terminals and chats at the same time, and if something fails or takes too long (large projects) it opens anyway instead of staying blank. New windows also open sooner.
- **Usage redesigned:** each agent shows its email next to its name (for example **Claude - email**) and only agents with visible usage appear, sorted from A to Z. Titles are in capitals and the history is more compact, with the time on the right (`now`, `23h`, `4d`) and a dot on the conversation you are using. The Today, 7 days and Total rows were removed.
- **Pin conversations:** the menu of each conversation in the history has **Pin** and **Unpin**. Pinned ones go to the top and cannot be deleted (not even with "Delete all").
- **Accounts:** the **Accounts** entry leaves the settings; each agent's email is now in Usage.
- **System color:** when on, the interface is tinted with mid tones, neither too dark nor too light, with a more visible hue.
- **Submenus:** they have a nearly opaque background, so what is behind no longer shows through.

## 1.5.7

### Changes

- **Markdown in preview:** `.md` files open in preview (and in the editor if they are empty). Double-clicking no longer goes back to the source: use the toolbar button. You can turn it off with the new editor setting **Markdown preview**.
- **Lower AI usage:** new steering limit in the editor settings (**Steering limit (tokens)**, 3000 by default): what does not fit goes to the guides list and the agent reads it when needed. You can also turn off **Suggest the next message**, which costs an extra call per reply, and the `.tutti` formats are no longer sent in projects that do not use it.
- **Shorter AGENTS.md:** the Tutti block only points to the configuration folder (`.tutti` or `.agents`) and its README, without listing everything inside.
- **Tutti tab:** Documentation shows how many documents it has, reads faster and the name field no longer loses focus while typing.
- **Fix:** going back to a project no longer opens extra terminals.

## 1.5.6

### Changes

- **What you left in each project is picked up again:** when you go back to a project, or open Tutti, its terminals come back, along with the active tab of the bottom panel (Terminal or Problems), its height and the terminal you were using. Open Claude and Codex chats come back too (their tabs and the latest messages), and your next message continues that conversation. It saves by itself whenever something changes.
- **History in the chat box:** with the box empty, **↑** and **↓** go through the messages you already sent in that conversation, like in a terminal; going all the way down brings back what you were typing.
- **"Send to agent" with the chat open:** if the chat is open, the file path (or the selected part of the editor) goes to its box instead of to a terminal agent.
- **Commit with more options:** the Git tab button now has an arrow with **Commit**, **Commit (amend last)**, **Commit and push** and **Commit and sync**. While an agent writes the commit message, a loading bar runs over the box.
- **Branch and sync in the footer:** the branch shows a `*` when there are uncommitted changes and, next to it, a button to sync (pull, push or check the remote) with the pending commits (`↓` and `↑`).
- **Problems panel:** it now also reports **syntax errors in open JSON files** (with their line), groups by file, has a **filter** (text, patterns like `**/*.ts` and `!` to exclude) and no longer counts unsaved changes as problems.
- **Bottom panel redesigned:** joined tabs, a terminal list on one side with an accent bar on the active one, and a trash button to close each.
- **Chat images:** they show as tags with a thumbnail, name and size, both when attaching them and in the sent message.
- **File menu:** "Rename" and "Delete" sit together, and the copy options form a single section.
- **Fix:** on narrow windows the editor no longer spills out of its column or covers the sidebar.

## 1.5.5

### Changes

- **Chat with Codex:** Tutti's chat now also talks to Codex (OpenAI), not just Claude. It uses the models and session of your Codex account and respects your commands, MCP servers and mentions ("@", "#"). With Codex, the Plan and Explorer modes only read; the others can write to the project.
- **Two chats at once:** the **Split chat in 2** button opens a second column, and each chat can run on Claude or on Codex. Each has its own conversation, permissions and questions.
- **Handing tasks between chats:** a chat can assign a task to the chat of the other agent (Claude ↔ Codex) and tells you when it finishes or fails.
- **Accounts:** a new **Accounts** section shows the email you are signed in with on Claude and on Codex.
- **`/init`:** creates an `AGENTS.md` for the repository (the standard both agents read) instead of a `CLAUDE.md`. With Codex you also get `/review` (reviews the uncommitted changes), `/new` and `/clear`.
- **Chat "+" menu:** upload a file from your computer, add context and browse the web.
- **Take the full width:** new editor setting. When on, opening a file splits the width into chat | editor; when off, the chat stays a small panel on the side.
- **Problems panel:** warns about unresolved merge conflicts and unsaved changes in the workspace.
- **Customizable shortcuts:** in the shortcuts view you can change any shortcut with a click (it warns if it is invalid, reserved or already used by another action) and go back to the default.
- **File menu in the title bar:** new window, open file or folder, open recent, save, save all, revert file, close editor, folder or window, and exit.
- **Create .tutti:** if the project has no `.tutti` or `.agents` folder, the Tutti tab offers to create it.

## 1.5.4

### Changes

- **Claude hands out tasks to other agents:** the chat connects to Tutti's MCP server, so Claude can assign work to OpenCode, Codex and the other open agents, and read their notices.
- **Your roles as subagents:** roles from `~/.agents/agents`, `~/.tutti/agents` and the project (if a name repeats, the project's wins) are available to Claude as subagents. Roles that ask for another agent are ignored. The roles list shows which one is working.
- **Subagent progress:** each one shows in its own block, with its tools, tokens and time, and its status (working, done, failed, stopped).
- **Claude's plan:** in Plan mode the plan is shown in full and you can **approve it**, **approve it and accept edits**, or **keep planning** with your changes.
- **Visible reasoning:** when the model supports it, the chat shows its summarized reasoning in a separate block.
- **`/btw` question:** a side question answered without interrupting or changing the conversation, even while Claude is working.
- **Suggested next message:** after each answer Claude proposes a message that shows as a placeholder in the box; **Tab** fills it in.
- **Tab** also picks the highlighted command or file in the "/", "#" and "@" lists.
- **Resume full conversations:** opening one from the history now also shows the reasoning, the tools with their results and what each subagent did, not just the text.
- **`/login` and `/logout` in the chat:** they open a terminal running `claude auth login` or `claude auth logout`, so you can sign in or out of Claude Code without leaving Tutti.
- **Copy code blocks:** hovering a code block (in the chat, plans, `/btw` and subagents) shows a button to copy it.

## 1.5.3

### Changes

- **Internal changes:** part of the code and the project structure was reorganized and simplified.

### Fixes

- The Claude chat finds commands and MCP servers (`npx`, anything installed with nvm or in the usual binary folders…) even when you open Tutti from the desktop launcher instead of a terminal. Before, they could fail to connect.

## 1.5.2

### Changes

- **Chat conversations as tabs:** each open conversation shows as a tab in the chat header, with its own X to close it, and **+** opens a new one. You cannot switch tabs while Claude is answering.
- **Resume Claude conversations:** clicking one in the history asks whether to open it in the Tutti chat (with what was said) or in the terminal.
- **What you ask from Tutti goes to the chat:** filling in AGENTS.md, creating hooks, specs or skills and applying a spec are sent to the chat, with the model, effort and mode you picked. The chat opens if it was closed.
- **The chat knows your project:** it reads its AGENTS.md and already knows the hook and spec formats, so those requests are shorter.

### Fixes

- The Tutti tab no longer rereads hooks, steering, skills, docs and specs from disk every 5 seconds: it reads them when it opens, when the chat finishes and when you come back to the window. AGENTS.md and the roadmap still update on their own.

## 1.5.1

### Fixes

- In the installed app, the Claude chat did not load models or "/" commands and could not send messages. It now works.


## 1.5.0

### Changes

- **Chat with Claude inside Tutti:** a panel next to the editor that uses your subscription, with no terminal needed. Live replies, per-tool permissions (with "Always"), questions with options, pasted or dropped images, and the conversation cost. Manual, Edit, Plan, Explorer and Auto modes, with model and effort to pick. It opens with the project, you can drag to widen it, and it remembers if you close it.
- **Mentions in the chat:** `@` searches files and folders; `#` brings in what your project has (specs, roles, roadmap, docs, hooks, steering, powers, files and git changes with their diff). What is added to the message shows under "Context sent to the AI".
- **Kiro-style specs instead of OpenSpec:** each spec is a `.tutti/specs/<name>` folder with `requirements.md`, `design.md` and `tasks.md`, and progress comes from its checkboxes.
- **More harnesses on the way:** more agents are being integrated into the chat, and Tutti will switch between their CLI and its own interface depending on what works best for each one.
- **AI usage through the SDK:** Claude plan limits and conversation titles come from the SDK.

### Fixes

- Powers that match what you ask for are offered on their own, without going through the MCP server. This only works in the built-in chat.
