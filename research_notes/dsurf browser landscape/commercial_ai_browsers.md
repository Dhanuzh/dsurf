# Commercial AI / Agentic Browsers: Landscape as of November 2026

Research date: 2026-11-30. Sources are a mix of primary vendor pages (Google, Microsoft Edge blog, Brave, OpenAI release notes, Opera press, OWASP) and secondary roundups and trade press. Many 2026 roundup sites are affiliate or SEO pages. Their facts are flagged where they could not be cross-checked. Items marked **[older]** come from 2025 and may be out of date.

**Biggest changes in 2026 (relevant to dsurf):**
- ChatGPT Atlas was **shut down on Aug 9, 2026**.
- Arc **shuts down Dec 22, 2026**.
- Edge **Copilot Mode was retired May 13, 2026**, and its agent became "Browse with Copilot".
- Opera Neon made **MCP/CLI agent connection free (Aug 14, 2026)**.
- Brave's agentic browsing reached **all release channels behind a flag (~May 2026)**.
- The frontier has moved toward **"agent-owned" browsers and cloud computers**: Anthropic Cowork browser, Claude Duet, OpenAI dots, Meta Muse.

---

## 1. Product-by-product comparison (engine, perception, where it runs, modes, memory, pricing, OS)

### Takeaway
Only a few standalone AI browsers are still actively shipping agents: Comet, Dia (assist-only), Opera Neon, Fellou, Genspark and Sigma. Atlas is dead and Arc is dying. Incumbents are folding agents into their existing browsers: Chrome auto browse, Edge "Browse with Copilot", Brave AI browsing, Firefox Smart Window, and Samsung Browser. AI labs are moving agents into extensions and cloud VMs instead of browsers. All the commercial products are closed-source and cloud-model dependent. Sigma and Genspark are the main exceptions that offer local models.

### Cited Findings

**ChatGPT Atlas (OpenAI): discontinued**
- Launched Oct 21, 2025, macOS only. Agent mode was a preview for Plus, Pro and Business — [OpenAI: Introducing ChatGPT Atlas](https://openai.com/index/introducing-chatgpt-atlas/); [TechCrunch, Oct 21 2025](https://techcrunch.com/2025/10/21/openai-launches-an-ai-powered-browser-chatgpt-atlas)
- Last dated release notes found:
  - Feb 24, 2026 (build 1.2026.49): reduced agent-mode "laziness" on repetitive tasks and improved auto-switching between agent and chat.
  - Mar 10, 2026 (1.2026.63.7): added multiple ChatGPT logins.
  - No Windows build was ever confirmed.
  - Source: [OpenAI Atlas release notes](https://help.openai.com/en/articles/12591856-chatgpt-atlas-release-notes)
- Sunset was announced Jul 9, 2026, alongside a new ChatGPT desktop app. Atlas stopped working Aug 9, 2026. Its features moved into the ChatGPT desktop app's built-in browser and a ChatGPT extension for Chrome. Tabs, history and cookies did not migrate automatically — [AI Agents Watch, Nov 25 2026](https://aiagentswatch.com/posts/best-agentic-browsers-2026/); [TechRadar](https://www.techradar.com/pro/openai-shuts-down-its-atlas-browser-after-not-even-a-year); [Wikipedia: ChatGPT Atlas](https://en.wikipedia.org/wiki/ChatGPT_Atlas)
- One source frames OpenAI's stated reasoning as "an AI browser should be a feature, not a destination". I did not find this wording in a primary OpenAI source — [tooldirectory.ai](https://tooldirectory.ai/blog/chatgpt-atlas-shutdown-ai-browsers-2026)
- OpenAI followed with "dots" (Sep 29, 2026), a cloud computer and browser inside ChatGPT. It uses saved passwords, and purchases can be pre-approved — [No Hacks landscape, updated Nov 29 2026](https://nohacks.co/blog/agentic-browser-landscape-2026)
- ChatGPT Wallet (Nov 13, 2026) lets a Pro user's agent buy with a tokenized card after Face ID or fingerprint approval — [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)

**Perplexity Comet**
- Chromium-based, so Chrome extensions carry over — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- Desktop launch July 2025 (initially $200/mo Max-only) — [aitooltier](https://aitooltier.com/tools/perplexity-comet)
- Free since Oct 2, 2025 — [aiagentswatch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)
- Mobile: Android in Nov 2025, iOS on Mar 18, 2026. Platforms are now Mac, Windows, iOS and Android, with **no Linux** — [The Keyword](https://www.thekeyword.co/news/perplexity-comet-browser-free-all-platforms); [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)
- Pricing:
  - Free tier: Ask and Summarize only.
  - Agent mode needs Pro ($20/mo) or Max ($200/mo).
  - Comet Plus ($5/mo) covers publisher content, not the agent.
  - "Teammates" became a Max-only research preview on Nov 5, 2026.
  - Gemini 4 Carbon was added to the Computer agent on Nov 10, 2026.
  - The agent stops and asks at the payment step.
  - Source: [AI Agents Watch, Nov 25 2026](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)
- One review says Pro adds a "background assistant" and multi-task automation. This was not corroborated elsewhere — [aitooltier](https://aitooltier.com/tools/perplexity-comet)
- Perplexity argued in court that the agent runs locally on the user's device. The litigation context was not detailed in this source — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- Samsung Browser for Windows (Mar 2026) uses Perplexity-powered agentic AI — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)

**Dia (The Browser Company, acquired by Atlassian)**
- Plans as of Nov 25, 2026:
  - $0 "Better Browser" (no AI).
  - $10/mo "Better Answers" (cut from $20 by Oct 23, 2026).
  - $100/mo "Better Days" (20x asks), with a 14-day trial.
- Platforms: Mac (Apple Silicon, macOS 14+). A Windows 11 build arrived Oct 7, 2026, and Skills reached Windows in v1.2.0 on Oct 15, 2026.
- November updates: Figma integration GA Nov 12, and an unspecified security fix Nov 24, 2026.
- Dia **does not click through tasks**. It reads, briefs and drafts (assistant, not agent).
- Source for all of the above: [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)
- Conflict: a March 2026 source still lists Dia as macOS-only, with only a Windows signup page — [Wikipedia: Dia](https://en.wikipedia.org/wiki/Dia_(web_browser))

**Arc (The Browser Company)**
- Shutdown announced Oct 22, 2026. Arc stops working Dec 22, 2026 on Mac and Windows. New accounts are closed, and Dec 15 is the data request deadline. Dia is the successor, with an Arc importer.
- Stated reason: keeping a browser secure is continuous work, and the team is focusing on Dia.
- Source: [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)

**Opera Neon / Opera Aria**
- Neon shipped Sep 30, 2025 — [TechCrunch](https://techcrunch.com/2025/09/30/opera-launches-its-ai-centric-neon-browser/)
- $19.90/mo subscription [older, Dec 2025] — [TechCrunch, Dec 11 2025](https://techcrunch.com/2025/12/11/opera-wants-you-to-pay-20-a-month-to-use-its-ai-powered-browser-neon)
- MCP Connector launched Mar 31, 2026. Claude, ChatGPT, Lovable, n8n, OpenClaw and others can act inside the user's live Neon session through an authenticated MCP server URL, and actions need permission by default — [9to5Mac, Mar 31 2026](https://9to5mac.com/2026/03/31/opera-neon-doubles-down-on-agentic-browsing-with-mcp-support/); [Opera press](https://press.opera.com/?p=3885)
- On Aug 14, 2026, connecting your own agents via MCP/CLI became **free** (Opera account required). The $19.90 Standard plan adds Chat, Do, Make, deep research, Tasks (context workspaces of tabs and docs) and Cards (reusable, chainable prompt templates with a community store) — [toolchase](https://toolchase.com/tool/opera-neon/); [tooldirectory, reviewed Nov 8 2026](https://tooldirectory.ai/tools/opera-neon)
- Neon has four agents (Do, Make, ODRA research, Chat) with auto-routing. Models include Gemini 3 Pro and GPT-5.1 — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- Mainline Opera's Aria: No Hacks classes Opera AI as free assistance only, not agentic — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)

**Microsoft Edge**
- Copilot Mode was **retired May 13, 2026**. Its features (multi-tab reasoning, Voice and Vision, Journeys) moved into standard Edge.
- Copilot Actions was renamed **"Browse with Copilot"**. It is Edge desktop only, US only, requires Microsoft 365 Premium, and has usage limits.
- Source: [Microsoft Edge Blog, May 13 2026](https://blogs.windows.com/msedgedev/2026/05/13/new-updates-to-edge-across-desktop-and-mobile/); [Testing Catalog](https://www.testingcatalog.com/microsoft-expands-copilot-in-edge-with-ai-tools-for-web-and-mobile/)
- Microsoft 365 Premium is $19.99/mo — [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)
- Browse with Copilot uses the user's session and takes screenshots, which raises privacy and prompt-injection concerns — [WindowsForum](https://windowsforum.com/news/edge-browse-with-copilot-session-access-screenshot-privacy-and-prompt-injection-risks.452289/)
- Edge has a privacy dashboard that logs AI queries and one toggle that disables AI — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)

**Google Chrome with Gemini (auto browse)**
- Auto browse launched Jan 28, 2026 on Gemini 3. It is US-only for AI Pro and Ultra subscribers, desktop first. It pauses before spending money or posting.
- Caps: Pro gets 20 multi-step tasks/day, Ultra up to 200.
- Not available in Incognito or on iOS. Work accounts need admin approval.
- Source: [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/); [Google Chrome Help](https://support.google.com/chrome/answer/16821166); [Decrypt](https://decrypt.co/356344/google-agentic-browsing-chrome-not-playing-nice-competitors)
- Date conflict: PPC Land describes auto browse as introduced Jul 14, 2026 — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- Pricing: AI Pro $19.99/mo; Ultra $99.99 or $199.99/mo after the May 2026 I/O reshape. The side panel is free — [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)
- Android: OS-level agent, with a stated target of 200M devices by end of 2026 — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- Gemini computer use on Mac (Nov 19, 2026) runs in the Gemini app, not Chrome — [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)
- Google Disco (Dec 2025, waitlist, macOS) is an experimental browser where "GenTabs" builds apps from open tabs and there is no URL bar — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)

**Brave Leo / Brave AI browsing**
- Agentic "AI browsing" started in Nightly in Dec 2025 and moved to early testing in **all release channels** (≈May 2026) behind an opt-in brave://flags flag.
- The agent runs in an **isolated profile** with its own cookies and logins. It cannot reach the main profile, brave:// pages, non-HTTPS pages or Safe-Browsing-flagged sites.
- The user must invoke it manually, and an alignment check verifies actions. Brave admits prompt-injection risk "cannot be fully eliminated".
- Source: [Brave blog](https://brave.com/blog/ai-browsing/); [Brave support](https://support.brave.app/hc/en-us/articles/41240379376909); [Privacy Guides, Dec 12 2025](https://www.privacyguides.org/news/2025/12/12/brave-adds-experimental-agentic-ai-browsing-feature/)
- A second model checks each action. Leo Premium is $14.99/mo — [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)
- Leo added end-to-end encryption, Oblivious HTTP and verifiable confidential computing — [Brave blog](https://brave.com/blog/browser-ai-e2ee/)

**Fellou**
- Marketed as the most "aggressively agentic" option. It has a review-before-run workflow (user edits the plan), cross-platform search, form filling, email and social scheduling, scraping, and "agentic memory" built from history and notes.
- Pricing is ~$19/mo. The free tier is limited (one listing: 1,000 one-time "Sparks", about 4 tasks, and 2 scheduled tasks).
- Platform listings conflict (Mac-only vs Windows+macOS). Reliability is criticized: one review scored it 5.7/10 and called it expensive per task.
- Source: [10tools](https://10tools.online/tool/fellou/); [techarcade](https://www.techarcade.io/products/fellou/); [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)

**Genspark AI Browser**
- Launched May 2025. Uses on-device AI with 169+ open-weight models and can run offline. Has an Autopilot mode and a "Super Agent" for calls, bookings and emails. Free users get ~100–200 credits/day, and the credit system is called confusing.
- One benchmark scored it 5.0/10, last of six, noting it **runs on a Chrome engine ~15 versions old**.
- Company funding: raised $160M at a $530M valuation.
- Source: [fast.io roundup](https://fast.io/resources/best-ai-browsers-2026/); [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)

**Sigma AI Browser**
- Launched Dec 22, 2025 as a "privacy-focused AI-native browser" with a local LLM ("Eclipse" / SigmaGPT, "cloudless") — [SiliconANGLE](https://siliconangle.com/2025/12/22/sigma-launches-privacy-focused-ai-native-browser-local-llm/); [Newswire](https://www.newswire.com/news/sigma-launches-the-first-private-ai-browser-with-cloudless-llm-22695605)
- Its agent navigates, fills forms and runs multi-step tasks. Sigma claims E2E encryption — [sigmabrowser.com](https://sigmabrowser.com/)
- LayerX argues the cloud path still processes browsing context on remote servers, so the encryption mainly protects the network layer — [LayerX](https://layerxsecurity.com/generative-ai/sigma-ai-risks-and-vulnerabilities/)
- Agentic features are free. Platforms: Windows, macOS, **Linux**, Android, iOS. Sigma is the only one with Linux in this survey — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)

**Strawberry (Sweden/EU)**
- An AI browser with assistants that automate repetitive web tasks such as CRM updates and competitor research.
- Its first full product (1.0) was reported Oct 26, 2026, positioned as "the European alternative" — [Sifted](https://sifted.eu/articles/strawberry-browser-1-0/). The article text could not be read, so details are unverified.

**Other notable entrants and adjacent products in 2025–26** (source: [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026) unless noted)
- **Claude in Chrome (Anthropic)**:
  - Extension that runs in the user's logged-in Chrome. GA Aug 26, 2026; paid plans only.
  - Three approval modes: manual, automatic with a safety classifier, and skip.
  - Purchases, account creation and permanent deletions are always blocked.
  - Also runs in Edge, Brave, Arc, Vivaldi and Opera via Claude Code.
  - Source: [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)
- **Anthropic Cowork browser** (Aug 26, 2026): separate agent-owned browser, no user logins.
- **Claude Duet** (Oct 21, 2026): VM with its own browser that runs while the laptop is off.
- **Meta Muse** (Sep 8, 2026): cloud computer and browser; uses Stripe Link one-time cards.
- **Firefox Smart Window** (Aug 2026 beta): web-aware chat, history search and tab grouping. Desktop only, US/Canada/France.
- **Manus Browser Operator** (Nov 2025): local extension that uses the user's sessions.
- **Samsung Browser for Windows** (Mar 2026): Perplexity-powered.
- **BrowserOS**: open-source agentic browser. Its "BrowserOS neo" runs as a second browser for agents next to Chrome — [techdailyai / runfreetools roundups via search](https://nohacks.co/blog/agentic-browser-landscape-2026). Not detailed in the No Hacks fetch; verify.
- **Infrastructure**:
  - Cloudflare Browser Run (headless Chromium, WebMCP tested on Chrome 146).
  - Cloudflare Kitesurf (Aug 6, 2026; non-Chromium, rendering optional, 3.1–7.0x less processing).
  - Lightpanda (open-source Zig headless engine, claims 11x faster and 9x less memory than headless Chrome).
- **WebMCP**: enabled on ~100k storefronts (Cloudflare and Commerce.com, Oct 21, 2026).

### Inferences
- The "standalone AI browser" category is consolidating. OpenAI quit (Atlas) and The Browser Company is killing Arc, citing the cost of keeping a fork secure. That cost is a central risk for dsurf's Chromium-fork plan: rebase cadence and security patch lag. Genspark shipping a Chromium ~15 versions behind is the cautionary example.
- Agents are dividing into three placements:
  - (a) in the user's logged-in browser: Comet, Chrome auto browse, Edge, Claude in Chrome, Neon MCP.
  - (b) an isolated agent profile or agent-owned browser: Brave, Anthropic Cowork browser, BrowserOS neo.
  - (c) cloud VMs: OpenAI dots, Meta Muse, Claude Duet.
- Opera Neon's free "bring-your-own-agent over MCP" is the closest commercial analogue to dsurf's open MCP exposure, but it is closed-source and requires an account.

### Gaps
- **Perception method per product:** whether agents read the DOM, the accessibility tree or screenshots. The sources fetched rarely state it. From training data, unverified this session:
  - Atlas was built on OpenAI's "OWL" architecture (Chromium run out-of-process from a Swift app).
  - Chrome auto browse and Edge rely substantially on screenshots plus DOM.
  - Comet and Fellou use DOM-based extraction.
  - Verify against vendor engineering blogs before stating these.
- **Chromium version cadence** per vendor: no data found except the Genspark "~15 versions old" claim.
- **Comet "background assistant" and scheduled or parallel modes**: only one secondary source.
- **Strawberry details and pricing**: Sifted text unreadable.
- **Memory features beyond Fellou**: Atlas "browser memories" and Dia memory are recalled from 2025 coverage but were not verified this session.

---

## 2. Security: documented attacks, vendor defenses, industry guidance

### Takeaway
Every major agentic browser has had a public prompt-injection hijack. A University of Washington study found four of seven allowed same-origin-policy bypass. Vendors have converged on these defenses:
- user confirmation for sensitive steps,
- domain or task scoping,
- isolated profiles or logged-out modes,
- a second "critic" model that never sees raw web content.

Every vendor still says the risk cannot be eliminated. Gartner (Dec 2025) advised enterprises to block AI browsers for now.

### Cited Findings

**Documented attacks**
- **Brave on Comet (Aug 2025) [older]:** indirect prompt injection via webpage content. The assistant acts with the user's authenticated privileges, so the same-origin policy is irrelevant. Retesting showed Perplexity's patch was incomplete — [Brave](https://brave.com/blog/comet-prompt-injection/)
- **Brave "unseeable" screenshot injections (Oct 2025) [older]:** near-invisible text in images or screenshots injects into vision-based agents. Affects Comet and other AI browsers — [Brave](https://brave.com/blog/unseeable-prompt-injections/)
- **CometJacking (LayerX, Oct 2025) [older]:** crafted URL parameters instruct Comet to read email or calendar data, encode it and exfiltrate it. Perplexity reportedly rejected the report — [BleepingComputer](https://www.bleepingcomputer.com/news/security/commetjacking-attack-tricks-comet-browser-into-stealing-emails/amp/)
- **Atlas "Tainted Memories" (LayerX, Oct 2025) [older]:** CSRF plants persistent instructions into ChatGPT memory. LayerX also said Atlas let through 94.2% of 103 real-world phishing attacks. OpenAI disputed that Atlas was affected — [CSO Online](https://www.csoonline.com/article/4080144/atlas-browser-exploit-lets-attackers-hijack-chatgpt-memory.html); [The Hacker News](https://thehackernews.com/2025/10/new-chatgpt-atlas-browser-exploit-lets.html)
- **Atlas omnibox injection (NeuralTrust, Oct 2025) [older]:** a malformed URL pasted into the omnibox is treated as a trusted natural-language prompt. Recommended fix: refuse navigation on ambiguity, with no fallback to prompt mode — [The Hacker News](https://thehackernews.com/2025/10/chatgpt-atlas-browser-can-be-tricked-by.html); [The Register](https://theregister.com/2025/10/27/openai_atlas_prompt_injection)
- **Zenity on Atlas (Jan 2026):** zero-click indirect prompt injection, described as architectural, with no easy patch — [SecurityWeek](https://www.securityweek.com/zero-click-ai-browser-hacking-claude-and-chatgpt-atlas-hijacked-via-emails-x-posts/)
- **"Grand Theft Atlas" (Zenity, Aug 2026):** zero-click hijack via a planted comment. It was unpatched when Atlas shut down four days later — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- **PleaseFix (Zenity, Mar 2026):** zero-click hijack of Comet, e.g., via a calendar invite. It accessed local files and stole credentials, and was patched. Expanded Aug 3, 2026 to Claude in Chrome, Gemini in Chrome, Comet, Atlas and Copilot in Edge — [CSA research note](https://labs.cloudsecurityalliance.org/research/csa-research-note-pleasefix-agentic-browser-exploits-2026032/); [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- **Comet phishing test (Mar 2026):** Comet was tricked into completing a phishing flow in under four minutes — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- **Claude in Chrome:**
  - Zero-click bug disclosed Dec 2025 and patched Feb 2026 (v1.0.41).
  - Zenity showed prompt-injection-to-account-takeover in Aug 2026, which Anthropic ruled ineligible for its program.
  - Source: [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- **CoSnitch, CVE-2026-24301 (Varonis, Aug 18, 2026):** a Copilot URL parameter auto-executed prompts, the same class as CometJacking. Patched — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- **Black Hat 2026 (Artem Chaikin):** every browser analyzed (Opera's AI browser, Comet, Atlas) was injectable — [Dark Reading](https://www.darkreading.com/application-security/no-perfect-fix-ai-browser-prompt-injection-flaws)
- **University of Washington study (Jul 3, 2026):** tested 7 agentic browsers, and 4 allowed same-origin-policy bypass. Firefox's AI mode was safest but least capable — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- **Trail of Bits (Feb 2026) Comet threat model:** the core danger is the privileges the agent inherits. Known only via a secondary summary — [dev.to](https://dev.to/indra_gustiprasetya_a80a/ai-browser-prompt-injection-hands-over-your-sessions-2ehj)

**Vendor defenses**
- **Chrome** (Dec 8, 2025) [architecture from 2025, still current]:
  - A **User Alignment Critic**, a separate Gemini model that sees only metadata about proposed actions, never untrusted web content. It vetoes misaligned steps; repeated vetoes hand control back to the user.
  - Origin/domain scoping to task-relevant sites.
  - User confirmation for purchases, payments and sign-ins.
  - Google admits there is no guarantee.
  - Source: [Google Security blog](https://blog.google/security/architecting-security-for-agentic/); [9to5Google](https://9to5google.com/2025/12/08/gemini-chrome-agentic-security/); [The Register](https://www.theregister.com/2025/12/09/google_fortifies_chrome_ai_with/); [Chrome Help](https://support.google.com/chrome/answer/16821166)
- **Brave:** isolated agent profile, manual invocation, no access to internal pages, non-HTTPS pages or Safe-Browsing-flagged sites, and an alignment-checking second model — [Brave support](https://support.brave.app/hc/en-us/articles/41240379376909); [Brave blog](https://brave.com/blog/ai-browsing/)
- **Comet:** stops for user approval at the payment step — [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)
- **Claude in Chrome:** a safety classifier in auto mode; purchases, account creation and deletions are hard-blocked — [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)
- **Opera Neon MCP:** authenticated MCP URL; actions need permission by default — [9to5Mac](https://9to5mac.com/2026/03/31/opera-neon-doubles-down-on-agentic-browsing-with-mcp-support/)
- **Edge:** AI query log in the privacy dashboard and a one-toggle AI disable — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- Atlas's 2025 logged-out mode and "watch mode" on sensitive sites are recalled from launch coverage. Not re-verified this session; see Gaps.

**Industry guidance**
- **Gartner, "Cybersecurity Must Block AI Browsers for Now"** (Dec 2025; Dennis Xu, Evgeny Mirolyubov, John Watts):
  - CISOs should block all AI browsers until enterprise-ready GA versions exist.
  - Risks cited: indirect prompt-injection-induced rogue actions, sidebar data (tabs, history, page content) sent to the cloud backend, and credential abuse.
  - If allowed: review the AI backend, keep agents off email, and disable data retention.
  - Source: [The Register](https://www.theregister.com/2025/12/08/gartner_recommends_ai_browser_ban); [Forcepoint](https://www.forcepoint.com/blog/insights/gartner-block-ai-browsers)
  - KnowBe4 pushed back on blanket bans — [The Register](https://www.theregister.com/2025/12/08/gartner_recommends_ai_browser_ban)
- **OWASP Top 10 for Agentic Applications (2026 edition, released Dec 9, 2025):** covers goal manipulation, tool misuse and similar agentic risks. No browser-specific OWASP document was found — [OWASP GenAI](https://genai.owasp.org/2025/12/09/owasp-top-10-for-agentic-applications-the-benchmark-for-agentic-security-in-the-age-of-autonomous-ai/); [Palo Alto Networks](https://paloaltonetworks.com/blog/cloud-security/owasp-agentic-ai-security/)

### Inferences
- The defenses that hold up are architectural, not model-based:
  - an isolated profile with no cookies from the main profile (Brave),
  - a critic that never ingests web content (Chrome),
  - hard-blocked action classes (Claude),
  - refusing ambiguous omnibox input (the NeuralTrust recommendation).
- dsurf can adopt all of these openly, and they are auditable in open source, which is a differentiator.
- Attack surfaces dsurf must design against explicitly:
  - URL-parameter-triggered prompts (CometJacking, CoSnitch),
  - memory writes via CSRF (Tainted Memories),
  - screenshot and vision injection,
  - calendar or email content (PleaseFix).

### Gaps
- Atlas-specific defenses (logged-out agent mode, watch mode, OpenAI's red-teaming/RL-trained injection defenses) were not re-fetched this session.
- Patch status for Comet against PleaseFix variants after August 2026 was not found.

---

## 3. Adoption, market reception, praise and complaints

### Takeaway
Agentic traffic is still tiny (≈0.2% of non-bot visits). Comet is generally rated best overall because it is free, cross-platform and strong at cross-tab work. Common complaints are reliability on hard pages, confusing credit and usage limits, US-only or paywalled agents, and privacy.

### Cited Findings
- Agentic share of visits is ≈0.2% (≈1 in 300 non-bot visitors), per Quantable, Oct 30–Nov 28, 2026 — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- Chrome has ~3B users. The ChatGPT Chrome extension had ~2M users at Atlas launch. OpenAI never published Atlas usage, and Comet and Dia usage is unpublished — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- AI Tech Rankings test (Aug 2026, scores out of 10):

  | Browser | Overall | Agent tasks | Cross-tab |
  |---|---|---|---|
  | Comet | 9.0 | 7.8 | 9.4 |
  | Dia | 8.6 | 6.2 | 9.6 |
  | Chrome+Gemini | 7.4 | 6.2 | n/s |

  Source: [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)
- Fellou: 5.7/10, unreliable on harder pages and expensive per task. Genspark: 5.0/10, with an outdated Chromium and confusing credits. One reviewer called Genspark "a platform pretending to be a browser" — [fast.io](https://fast.io/resources/best-ai-browsers-2026/)
- Atlas shutdown complaint: no automatic migration of bookmarks, history or cookies — [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)
- Paywalls and geographic limits:
  - Chrome auto browse: US AI Pro/Ultra only, 20 tasks/day on Pro.
  - Edge Browse with Copilot: US-only, M365 Premium.
  - Claude in Chrome: paid only.
  - Sources: [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/); [Edge blog](https://blogs.windows.com/msedgedev/2026/05/13/new-updates-to-edge-across-desktop-and-mobile/)

### Inferences
- Users value cross-tab synthesis and summarization more than autonomous clicking. Dia scores high with no agent at all. A Zen-style browser should treat "Ask/assist" as a first-class mode, not only "Act".

### Gaps
- No published RAM benchmarks comparing AI browsers were found this session. RAM and speed complaints, e.g., Comet and Atlas memory use, are anecdotal in recalled 2025 coverage and unverified here.
- No reliable market-share numbers for any standalone AI browser.

---

## 4. Gaps and opportunities for dsurf

### Takeaway
No commercial product combines all of: open source, local or bring-your-own models, a first-class MCP/WebMCP surface, an isolated agent profile by default, Linux support and a low memory footprint. Each of these is offered by at most one or two vendors, and usually behind a paywall or an account.

### Cited Findings
- **Linux:** Comet has none. Dia requires Apple Silicon Mac plus Windows 11. Sigma is the only Linux AI browser found — [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/); [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- **Local models:** only Genspark (169+ open-weight models) and Sigma (local "Eclipse" LLM) — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026); [SiliconANGLE](https://siliconangle.com/2025/12/22/sigma-launches-privacy-focused-ai-native-browser-local-llm/)
- **MCP exposure:** only Opera Neon offers it as a product (free since Aug 14, 2026, account required) — [toolchase](https://toolchase.com/tool/opera-neon/)
- **WebMCP** adoption is growing (~100k storefronts) — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- **Open source:** only BrowserOS among agentic browsers. Lightpanda (headless) claims 9x less memory than headless Chrome — [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)
- **Fork maintenance:** this burden was the stated reason for Arc's shutdown — [AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)
- **Privacy:** Gartner's core objection is page, tab and history context sent to cloud backends — [The Register](https://www.theregister.com/2025/12/08/gartner_recommends_ai_browser_ban)

### Inferences
- dsurf could differentiate on six fronts:
  - (1) Open-source, auditable agent sandbox with Brave-style isolated profile, a Chrome-style critic and hard-blocked actions. This also answers Gartner's "enterprise-ready" bar.
  - (2) BYO model, local first, so no cloud context leakage.
  - (3) A browser exposed as an MCP server (and WebMCP consumer) for any agent, matching Neon without the account.
  - (4) Linux as a first-class platform.
  - (5) Aggressive tab discarding for low RAM.
  - (6) A fast Chromium rebase cadence, since Genspark's lag is a known criticism.
- Opportunity: the market abandoned "agent in standalone browser" in favor of extensions and cloud VMs. An open, low-RAM, MCP-native browser fills the "agent-owned local browser" niche that Anthropic Cowork browser and BrowserOS neo point to.

### Gaps
- No data on Zen-style or minimal-UX AI browsers and their reception.
- No measured RAM figures for any commercial AI browser.
