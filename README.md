# TuxForge

An addon manager and talent planner for **WoW Forever** on Linux. Formerly called ForeverForge, then ForeverAnvil.

**[Website](https://casualty.games/tuxforge/)** · **[Download the latest release](https://casualty.games/tuxforge/download)**: grab `TuxForge-<version>-x86_64.AppImage` and open it with Gear Lever, or make it executable and run it.

![My addons: every installed addon, checked for updates in one click](docs/screenshots/my-addons.png)

## Features

- **Keep addons up to date.** Check every addon for updates in one click and update them all at once, see what changed first, or let TuxForge check every few hours and notify you or install them by itself. Every update is backed up, so you can undo it.
- **Find new addons.** Search Forever addons, see what's inside before installing, and install with one click. Missing dependencies are found for you.
- **Plan talents.** Build your talent tree on the real Forever trees, read from your own game, with icons and full tooltips.
- **Import builds.** Browse popular community builds and leveling orders from Talents Forever, or paste links from Talents Forever, ForeverTalent or Icy Veins.
- **Follow your build in game.** An optional small addon shows your next talent while you level and makes it glow in the talent window. It follows a build per spec, and the app shows each of your characters' progress.
- **TuxForge in game, too.** The same addon adds a window you open with /tux or the minimap button: all your characters, an item search across their bags and banks, professions and crafting cooldowns, lockouts, this session's loot, gold and deaths, and your talent build. It says hello at login with your rested XP and anything that's ready.
- **Spot broken addons.** A health check finds addons WoW won't load, like folders unpacked one level too deep, and fixes them in one click. Lua errors addons throw in game are listed too, by addon, with an update right there when one is waiting.
- **See all your characters.** Level, gold, stats, professions and time played for every character in one place, plus what's in their bags, bank and gear, with a search across all of them.
- **Rested XP and lockouts.** How much rested XP each character has built up while logged out and when they'll be fully rested, plus their dungeon and raid lockouts and when each resets.
- **Session recaps.** After each play session, see what it brought: levels, XP from quests and kills, XP per hour, where your gold came from and went, gear changes, dungeon runs, quests, loot, zones and skill-ups.
- **Track your progress.** Charts of each character's level, gold and XP per hour over time, a leveling timeline, how long until the next level and max level at your pace, and a summary of your week across all characters.
- **Play.** Open Battle.net on WoW Forever, ready to play, straight from the app.
- **Back up your settings.** Save and restore your UI layouts, keybindings and addon settings, by hand or automatically every day or week.
- **Share your setup.** Export your addon list and install it all on another PC.
- **Updates itself.** New versions of TuxForge install from inside the app.

## Screenshots

### My addons

![My addons: every installed addon, checked for updates in one click](docs/screenshots/my-addons.png)

### Discover

![Discover: the most popular Forever addons, ready to review and install](docs/screenshots/discover.png)

### Talents

![Talents: planning a build on Forever's talent trees, followed in game by your character](docs/screenshots/talents.png)

### Characters

![Characters: gold, location, time played and professions for every character](docs/screenshots/characters.png)

### Sessions

![Sessions: a recap of each play session with XP, gold, loot and quests](docs/screenshots/sessions.png)

### Progress

![Progress: a character's level, gold and XP per hour over time, with a summary of the week](docs/screenshots/progress.png)

### Backups

![Backups: undo any update, and save your UI settings](docs/screenshots/backups.png)

### Settings

![Settings: game folder, tray, and scheduled update checks and backups](docs/screenshots/settings.png)

![TuxForge offering its own update in Settings](docs/screenshots/app-update.png)

## TuxForge in game

The optional TuxForge addon (turn it on from the Talents page) adds a window to WoW itself. Type `/tux` or `/tf`, or click its minimap button, to open it. Drag it anywhere and resize it from its bottom-right corner. When you log in, one line in chat tells you your rested XP, which crafting cooldowns are ready and which lockout resets next.

In the game's talent window, your next talent glows and every talent left in your build is listed beside it:

![The next talent of your build glowing in the game's talent window](docs/screenshots/in-game-talents.jpg)

<table>
  <tr>
    <td width="50%"><b>Overview</b>: your XP and rested XP, gold, time played and how this session is going<br><img src="docs/screenshots/ingame-overview.png" alt="Overview: your XP and rested XP, gold, time played and how this session is going"></td>
    <td width="50%"><b>Characters</b>: every character on the account, with rested XP, gold and when you last played them<br><img src="docs/screenshots/ingame-characters.png" alt="Characters: every character on the account, with rested XP, gold and when you last played them"></td>
  </tr>
  <tr>
    <td width="50%"><b>Items</b>: a search across the bags, banks and gear of all your characters<br><img src="docs/screenshots/ingame-items.png" alt="Items: a search across the bags, banks and gear of all your characters"></td>
    <td width="50%"><b>Professions</b>: skill levels and crafting cooldowns<br><img src="docs/screenshots/ingame-professions.png" alt="Professions: skill levels and crafting cooldowns"></td>
  </tr>
  <tr>
    <td width="50%"><b>Lockouts</b>: saved dungeons and raids and when they reset<br><img src="docs/screenshots/ingame-lockouts.png" alt="Lockouts: saved dungeons and raids and when they reset"></td>
    <td width="50%"><b>Session</b>: this session as it happens, and every earlier one<br><img src="docs/screenshots/ingame-session.png" alt="Session: this session as it happens, and every earlier one"></td>
  </tr>
  <tr>
    <td width="50%"><b>Talents</b>: every point your build still has to go<br><img src="docs/screenshots/ingame-talents.png" alt="Talents: every point your build still has to go"></td>
    <td width="50%"><b>Settings</b>: the minimap button, the login summary and the talent panel<br><img src="docs/screenshots/ingame-settings.png" alt="Settings: the minimap button, the login summary and the talent panel"></td>
  </tr>
</table>

## Getting started

1. Open TuxForge. It finds WoW Forever in Steam automatically; if not, set the folder in **Settings**.
2. Go to **My addons** and choose **Check for updates**.
3. Close WoW, then choose **Update all**.
4. Find new addons in **Discover**, and plan your talents on the **Talents** page.

## Good to know

- Linux only, as an AppImage. FUSE is needed to run it.
- No account or API key needed.
- TuxForge reads your game's data files but never changes them, and never touches the running game. The Play button only opens Battle.net on WoW Forever.
- Close WoW before updating, restoring or uninstalling addons.

## More

- [How it works](docs/DETAILS.md): update sources, safety checks, talents, the in-game addon, development and releases.
- [What's new](CHANGELOG.md)

## License

TuxForge is free software under the [GNU General Public License v3.0 or later](LICENSE): you can use, study, change and share it, and versions you share must stay under the same license.

The TuxForge name and logo aren't covered by the license. If you share a changed version, give it another name and logo. TuxForge is a fan-made tool and isn't affiliated with or endorsed by Blizzard Entertainment or WoW Forever. Game data and icons are read from your own game and belong to their owners.
