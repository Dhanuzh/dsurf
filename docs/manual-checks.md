# Manual checks

Things the automatic selftest cannot do (they need a real mouse, a real
crash, or a person's eyes). Run them before a release, on Windows 11.

1. **Files dropped on the sidebar.** Drag two files from File Explorer onto
   the sidebar: each opens in a new tab.
2. **Files dropped on a page.** Drag a file onto an upload box (e.g. a mail
   draft): it attaches.
3. **Links dropped on the sidebar.** Drag a link from a page onto the
   sidebar: it opens as a tab, with a "Bookmark it" button. Onto a folder:
   it opens in that folder.
4. **First-run tour.** Start with a new profile
   (`dsurf.exe --user-data-dir=%TEMP%\dsurf-new --no-single-instance`):
   the "Make it yours" step shows Glass, Mouse gestures and a calendar
   link; the choices stick.
5. **Loading fill.** Open a slow page: the address pill fills from the
   left while it loads.
6. **Glass.** With dsurf in front, the sidebar, Ctrl+K bar and right-click
   menu show the desktop blurred behind them; in compact mode (Ctrl+S) the
   floating sidebar is solid dark.
7. **Mouse gestures.** On a page, hold the right button and draw left: back.
   A plain right-click still opens the menu.
8. **Ctrl+Tab.** Hold Ctrl, press Tab twice, let go: the third most recent
   tab is in front.
9. **Crash note.** (Optional) after a crash, the next start says so and
   "Show notes" opens the folder.
10. **Agent question (dcode-ai).** With the dcode-ai engine, ask something
    that makes it ask you a choice: the panel shows the choices; picking one
    continues the run.
