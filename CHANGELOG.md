# Changelog

Notes under **Unreleased** become the next release's notes on Codeberg and in
the app's "What's new" when `release.sh` runs. Write them for players, not
developers.

## Unreleased

- Builds imported from a talent site keep their link: an "Open on …" button opens the build's page again at any time.
- The Talents page opens straight away: talent trees are saved after the first read and shown at once, while the game is checked in the background for a new build or hotfixes.
- Follow your build in game: a toggle on the Talents page adds a small ForeverForge addon. While you have a talent point to spend, its panel shows your next talents for the build chosen for your character's class, when each is due, how many points you have to spend, and points spent outside the plan. /ff or the minimap button turns the panel on or off (/ff help lists the rest), and it has a minimap button. With the game's talent window open, the next talent to take glows cyan with an arrow above it, while you have a point to spend.
- Find builds now lists Talents Forever's most popular community builds for each class (about 40 per class, sorted into leveling, PvE and PvP), each importable in one click. Each spec's leveling order is listed too, in the order players take the points, and the other builds are leveled in their spec's order where it fits instead of one tree after another.
- Fixed: buttons that open a website or folder did nothing in the AppImage. The browser launcher inherited the AppImage's bundled libraries; programs on your system now start with a clean environment.
- Find builds on the Talents page: look up ForeverTalent's published build for a class and import it in one click, and paste Icy Veins calculator links, which import with the guide's exact leveling order.
- Talent tooltips show each talent's description with its numbers for the current rank, plus the next rank's.
- Talents now use Forever's real talent trees (467 talents, including Forever's new ones like Spearing Strike and Fingers of Frost), all named and with icons.
- Import builds from ForeverTalent links and the game's own v9_ build codes, and copy any build as a v9_ code. Imported builds get an automatic leveling order.
- ForeverForge remembers its window size and whether it was maximized, and its position where the desktop allows it.
- New Talents page: plan builds for every class on Forever's own talent trees, read straight from your installed game so they always match your version, with the game's icons, tree artwork and prerequisite arrows. Set your level to see what to take next, save several builds per class, and share them with build codes.
- Beta and alpha releases per addon: choose which releases each addon updates to. Addons that only publish betas (like RushForever) now say so, with a button to allow them, instead of an error.
- Missing dependencies: addons whose required addons aren't installed are flagged, and ForeverForge can find, review and install what's missing.
- Pin an addon to keep its current version, or skip one release. Held-back updates aren't offered or counted until you unpin, or a newer release than the skipped one arrives.
- Quick filters on My addons (updates, couldn't check, unmapped, missing dependency, out of date, pinned) and sorting by recently installed or updated.
- Discover opens on the most popular Forever addons, with an option to hide ones you already have.
- See what's new before updating an addon: when a release includes a changelog, it appears under the update and in Discover's Review.
- Back up and restore your saved settings (the WTF folder: UI layouts, keybindings and addon settings) from the Backups page. Restoring backs up your current settings first, so it can be undone.
- Export your addon list to a file, and import one to install everything on it, for a new PC or to share a setup. Each addon is checked before anything is installed.
- After an update check, a summary shows how many updates are available and how many addons couldn't be checked, with the reasons one click away.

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
