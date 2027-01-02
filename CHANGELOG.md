# Changelog

Notes under **Unreleased** become the next release's notes on GitHub and in
the app's "What's new" when `release.sh` runs. Write them for players, not
developers.

## Unreleased

## 1.11.1

- **Finds WoW installed through Lutris.** Auto-detect now looks in your Lutris games and in Wine prefixes under ~/Games and ~/.wine, not only in Steam.
- **A Browse button** in Settings opens your desktop's folder picker. Choose your World of Warcraft folder (or the Wine prefix, or `_forever_`) and TuxForge finds the Forever AddOns folder inside it.
- **Addons made of several folders count once.** Translations and modules, such as Polestar's translations or DBM's modules, now show under their addon instead of as addons of their own.
- **Addons for other WoW versions are set apart.** Folders made only for retail or Classic move to their own "Other WoW versions" view and no longer count as installed.

## 1.11.0

- **A TuxForge window in game.** Type /tux or /tf, or click the minimap button, to open it. Its tabs: Overview (your XP and rested XP, gold, time played and how this session is going), Characters (every character on the account), Items (search the bags, banks and gear of all your characters at once), Professions, Lockouts, Session (this session and your earlier ones), Talents and Settings. Drag it anywhere and resize it from its bottom-right corner.
- **Crafting cooldowns.** Transmutes, Mooncloth and the Salt Shaker show when they're ready, in game and on the Characters page.
- **A summary when you log in.** One line in chat with your rested XP, cooldowns that are ready on any character and the next lockout to reset. Turn it off in the window's Settings tab or with /tux summary.
- **Deaths in your recaps.** Sessions now list where and when each death happened.
- Right-click the minimap button, or type /tux panel, to turn the talent panel on or off. /tux search linen opens the window and looks for an item.
- After updating TuxForge, restart WoW once (not just /reload) so the game finds the window's new pictures.

## 1.10.0

- **Rested XP, as it is now.** The Characters page shows how much rested XP each character has built up while logged out, not just what they had when they left, and when they'll be fully rested. Resting outside an inn or a city? It says so, since rest builds four times slower there. TuxForge checks its estimate against the game each time you log in.
- **Dungeon and raid lockouts.** See which dungeons and raids each character is saved to, how many bosses are down, and when each one resets.
- **Lua errors, found for you.** My addons now lists the addons that threw Lua errors in game, how often and when, with the full message. If an update is waiting, update it right there; if you've updated since, it says the error may be fixed.
- After updating TuxForge, log in or /reload once so the in-game addon starts recording the new details.

## 1.9.0

- **New Progress page.** See how your characters grow over time: level by time played, gold over time and XP per hour for each session, with a leveling timeline of when you reached each level and how long it took. It estimates how long until your next level and until max level at your recent pace.
- **Your week at a glance.** Progress opens with this week across all your characters (time played, levels, gold and sessions, compared with last week), your best session, and how each character did.
- **Your full history is kept.** The in-game addon only remembers your latest 200 sessions; TuxForge now keeps every one, so Sessions and Progress go back as far as you've played with it. From this version the addon also notes the moment of each level-up and your time played, so leveling times are exact.
- **Check for updates every few hours.** Settings → Updates and backups can now check every 3, 6 or 12 hours while TuxForge runs, also from the tray, and a desktop notification tells you when updates are ready. Click it to open TuxForge.
- **Install updates automatically**, if you like: when it's on, a scheduled check installs the updates it finds, as long as WoW isn't running. Every addon is backed up first, as always, and pinned or skipped updates are left alone.
- **See what changed before you update.** When an addon release doesn't include its own changelog, TuxForge now shows the notes the author posted on CurseForge.
- **Automatic settings backups.** Back up your UI layouts, keybindings and addon settings every day or every week. The latest 10 automatic backups are kept; ones you make yourself are never deleted automatically.
- Dropdown menus no longer show an empty row, and match the rest of the app.

## 1.8.1

- **ForeverAnvil is now TuxForge.** Sorry for the second rename in a day: Forever Anvil turned out to be a popular WoW Forever addon too, and it even uses the same addon folder. TuxForge is a name nobody else uses here. As before, everything carries over by itself the first time TuxForge opens: settings, saved builds, backups, API key, addon links, characters and session history.
- The in-game addon is now called TuxForge too, and replaces the ForeverAnvil or ForeverForge one this app made, keeping your builds. Its command is `/tux` (or `/tuxforge`). The CurseForge addons ForeverForge and Forever Anvil are never touched.
- The website moved to [casualty.games/tuxforge](https://casualty.games/tuxforge/). Old links still work.
- New icon: a penguin on the anvil, instead of the F in the flames.

## 1.8.0

- **ForeverForge is now ForeverAnvil.** A popular WoW Forever addon on CurseForge is also called ForeverForge, and the two even used the same addon folder. Nothing else changes: your settings, saved builds, backups, API key, addon links, characters and session history all carry over by themselves the first time ForeverAnvil opens.
- The in-game addon is now called ForeverAnvil too, and replaces the old one by itself, keeping your builds. Its command is now `/fanvil` (`/ff` is gone). A ForeverForge addon you installed from CurseForge is never touched.
- The website moved to [casualty.games/foreveranvil](https://casualty.games/foreveranvil/). Old links still work.
- App updates now come from downloads.casualty.games, still signed with the same key.

## 1.7.2

- Fixed: after reopening ForeverForge, My addons said "Checked 33 min ago" but listed every addon as Not checked when "Check for updates when ForeverForge opens" was off. The last check's results now come back every time.

## 1.7.1

- Fixed: backup sizes over a gigabyte showed as "1.1BB". Sizes now read like 3.2 MB or 1.1 GB.

## 1.7.0

- Session recaps: a new Sessions page shows what each play session brought, for every character: time played, levels and XP gained (from quests, kills and other, with XP per hour and time to the next level), gold earned and spent and what on (quest rewards, loot, vendors, repairs, training, flights, mail, auction house, trades), gear changes, dungeon and raid runs with bosses beaten, quests turned in, loot, kills, deaths, zones visited and profession skill-ups, plus totals for the week. Each kind of data has its own section. In game, /ff recap shows the session so far. Recaps appear after you log out or /reload.
- Confirmations (updating addons, restoring a backup, deleting a build, removing the CurseForge key) open in the app's own style instead of a plain system box. The update dialog lists each folder it will replace and says it's backed up first.
- Fixed: after logging out, character cards showed the level from when you logged in, an empty XP bar, item level 0 and no talents. The addon now keeps what it read while you played.

## 1.6.0

- In game, a scrolling list beside the talent window shows every talent left in your build, with the level each is due. Hover a talent for its tooltip. /ff list hides or shows it.
- Fixed: a character's gold showed as 0c after logging out or closing the game. The addon now keeps the gold it last saw while you played.
- Character cards list one profession per line.
- Removed the Skills button from character cards: WoW Forever's client doesn't share the Skills window's list, so it never had anything to show. Professions are still listed on each card.

## 1.5.0

- Character cards have Stats and Skills: the character sheet (health, attributes, melee, ranged, spell and defense numbers, resistances) and every skill from the game's Skills window, such as weapon skills, defense, professions and languages, with progress bars. Log in to each character once to record them.
- In game, the talent window now always marks your next talent. The glow and arrow are grey while you have no point to spend and turn blue when you do.

## 1.4.1

- Fixed: characters' bags and gear showed as empty after logging out or closing the game. The addon now saves what they held just before you left.

## 1.4.0

- Updating ForeverForge now updates the in-game addon too. WoW loads the new version the next time you log in or /reload.
- Find an item on any character: the Characters page searches every character's bags, bank and equipped gear, with the game's own item icons. Show items on a character card lists what they carry. Log in to each character once (and open the bank) to record it.
- Hover over an item to see its tooltip as the game shows it: binding, slot, armor, stats, durability, requirements, flavor text and sell price.
- Character cards show the guild in guild green.

## 1.3.4

- Fixed: addons you just updated showed "Not checked". They now show as Current.

## 1.3.3

- Left-clicking the tray icon now opens ForeverForge. Right-click it for Show and Quit.

## 1.3.2

- Fixed: opening ForeverForge from the applications menu while it was hidden in the tray started a second copy. It now brings the open window back instead.

## 1.3.1

- Fixed: the Play button and game version at the bottom of the sidebar were pushed off screen on long pages like My addons and Discover. The sidebar now stays in view while the page scrolls.

## 1.3.0

- Closing the window now minimizes ForeverForge to the system tray. Use the tray icon's menu to show it again or quit. Choose "Quit ForeverForge" under Settings → Closing the window to have closing quit instead.
- Play button: opens Battle.net on WoW Forever, ready to press Play, starting Battle.net through Steam first if it isn't running. (Battle.net doesn't let other apps press Play for you.)
- New Characters page: every character's level, XP and rested XP, gold, zone, professions, item level, time played and when you last played, with your gold and time played added up across all of them. The ForeverForge addon records this when you log out or /reload.
- Addon health check on My addons: finds addons WoW won't load and says why. That covers folders unpacked one level too deep or under the wrong name (fixed in one click, with leftovers kept in a backup), folders with no addon in them, addons turned off on every character, and out-of-date addons while "Load out of date AddOns" is off.

## 1.2.0

- Both specs in game: choose a build for each class's Primary and Secondary talents, and the ForeverForge addon follows whichever spec is active.
- Your characters on the Talents page: the addon notes each character's level and talents when you log out, and the app shows how far each is through its build, its next talent and any points off the plan. Give a character its own build if it shouldn't follow its class's.
- Fixed: backups of one folder said "1 folders".
## 1.1.0

- New Talents page: plan builds for every class on Forever's own talent trees (all 467 talents, including Forever's new ones like Spearing Strike and Fingers of Frost), read straight from your installed game so they always match your version, with the game's icons, tree artwork and prerequisite arrows. Tooltips show each talent's description with its numbers for the current rank and the next. Set your level to see what to take next, save several builds per class, and share them with build codes or as the game's v9_ codes. After the first visit the page opens straight away, and checks in the background for a new game build or hotfixes.
- Find builds: look up Talents Forever's most popular community builds for each class (about 40 per class, sorted into leveling, PvE and PvP) and import one in one click. Each spec's leveling order is listed too, in the order players take the points, and other builds are leveled in their spec's order where it fits. You can also paste links from Talents Forever, ForeverTalent and Icy Veins calculators (Icy Veins links keep the guide's exact order), or v9_ codes. Imported builds keep their link, so you can open the build's page again at any time.
- Follow your build in game: a toggle on the Talents page adds a small ForeverForge addon. While you have a talent point to spend, its panel shows your next talents for the build chosen for your character's class, when each is due, and points spent outside the plan. With the game's talent window open, the next talent to take glows cyan with an arrow above it, and it follows your clicks before you apply them. /ff or the minimap button turns the panel on or off; /ff help lists the rest. The addon only shows your plan: it never learns or changes talents.
- Beta and alpha releases per addon: choose which releases each addon updates to. Addons that only publish betas (like RushForever) now say so, with a button to allow them, instead of an error.
- Missing dependencies: addons whose required addons aren't installed are flagged, and ForeverForge can find, review and install what's missing.
- Pin an addon to keep its current version, or skip one release. Held-back updates aren't offered or counted until you unpin, or a newer release than the skipped one arrives.
- Quick filters on My addons (updates, couldn't check, unmapped, missing dependency, out of date, pinned) and sorting by recently installed or updated.
- Discover opens on the most popular Forever addons, with an option to hide ones you already have.
- See what's new before updating an addon: when a release includes a changelog, it appears under the update and in Discover's Review.
- After an update check, a summary shows how many updates are available and how many addons couldn't be checked, with the reasons one click away.
- Back up and restore your saved settings (the WTF folder: UI layouts, keybindings and addon settings) from the Backups page. Restoring backs up your current settings first, so it can be undone.
- Export your addon list to a file, and import one to install everything on it, for a new PC or to share a setup. Each addon is checked before anything is installed.
- ForeverForge remembers its window size and whether it was maximized, and its position where the desktop allows it.
- Fixed: buttons that open a website or folder did nothing in the AppImage. Programs on your system now start with a clean environment instead of the AppImage's bundled libraries.

## 1.0.1

- New setting: check for ForeverForge updates when the app opens (on by default).
- Checking for app updates from Settings now shows the result right under the button.

## 1.0.0

First release as an AppImage.

- Find and install Forever addons from Discover, including a live CurseForge lookup for addons the catalogue misses.
- Check for and apply updates, with automatic backups you can restore, delete or clean up after a set number of days.
- Uninstall addons (they go to Backups, so you can reinstall them).
- Link addons the app couldn't identify to their CurseForge project.
- Reads your installed WoW Forever version, and offers out-of-date releases after a patch until addons catch up.
- ForeverForge updates itself from signed releases.
