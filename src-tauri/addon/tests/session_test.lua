-- Session recaps: what the addon records between login and logout.
dofile("harness.lua")
EventRegistry = { RegisterCallback = function() end }
LEVEL = 20
dofile("Build.lua")
NOW = 1000000
time = function() return NOW end
XP, XPMAX, MONEY, ZONE = 500, 1000, 50000, "Elwynn Forest"
function UnitXP() return XP end
function UnitXPMax() return XPMAX end
function GetMoney() return MONEY end
function GetRealZoneText() return ZONE end
function UnitGUID() return "Player-1" end
function GetTitleText() return "The Fargodeep Mine" end
function GetItemInfo(link)
  local id = tonumber(tostring(link):match("item:(%d+)") or link)
  if id == 2589 then return "Linen Cloth", nil, 1, nil, nil, nil, nil, nil, nil, 132889 end
  if id == 15005 then return "Primal Batskin Gloves", nil, 2, nil, nil, nil, nil, nil, nil, 132952 end
end
-- Repairs are seen by hooking the game's repair function.
function RepairAllItems() end
function hooksecurefunc(name, fn)
  local orig = _G[name]
  _G[name] = function(...) orig(...); fn(...) end
end
-- Gear by slot: item IDs, with blue links.
GEAR = { [1] = 1001, [5] = 1005 }
NAMES = { [1001] = "Old Hat", [1005] = "Old Robe", [2002] = "Sparkmetal Coif" }
function GetInventoryItemID(_, slot) return GEAR[slot] end
function GetInventoryItemLink(_, slot)
  local id = GEAR[slot]
  return id and ("|cff0070dd|Hitem:%d::::::::|h[%s]|h|r"):format(id, NAMES[id])
end
function GetInventoryItemQuality(_, slot) return GEAR[slot] and 3 end
function GetInventoryItemTexture(_, slot) return GEAR[slot] and 130000 + slot end
function GetDetailedItemLevelInfo(link) return 30 end
-- Instances: INSTANCE is the dungeon the character is in.
function IsInInstance() return INSTANCE ~= nil, INSTANCE and "party" or "none" end
function GetInstanceInfo() return INSTANCE or "Duskwood", INSTANCE and "party" or "none", 1, "Normal" end
-- The addon must not touch the combat log: this client blocks it.
function CombatLogGetCurrentEventInfo() error("combat log used") end
dofile("TuxForge.lua")
local function cur() return TuxForgeDB.sessionNow["Thrall-Forever"] end

-- Events this client reserves for the Blizzard UI: registering one gets
-- the addon blocked.
for _, ev in ipairs({ "COMBAT_LOG_EVENT_UNFILTERED", "COMBAT_LOG_EVENT" }) do
  assert(not REGISTERED[ev], ev .. " registered")
end
fire("PLAYER_ENTERING_WORLD", true, false)
assert(cur(), "no session started")
-- Play: XP, a level-up (XP wraps), gold in and out, a quest, loot, kills, a death, a new zone.
XP = 900; fire("PLAYER_XP_UPDATE", "player")
XP, XPMAX = 150, 1200; fire("PLAYER_XP_UPDATE", "player"); LEVEL = LEVEL + 1; fire("PLAYER_LEVEL_UP", LEVEL)
MONEY = 62000; fire("PLAYER_MONEY")
MONEY = 60000; fire("PLAYER_MONEY")
fire("QUEST_COMPLETE"); fire("QUEST_TURNED_IN", 62, 300, 1200)
fire("CHAT_MSG_LOOT", "You receive loot: |cffffffff|Hitem:2589::::::::|h[Linen Cloth]|h|rx2.")
fire("CHAT_MSG_LOOT", "You receive loot: |cffffffff|Hitem:2589::::::::|h[Linen Cloth]|h|r.")
fire("CHAT_MSG_LOOT", "You receive item: |cff1eff00|Hitem:15005::::::::|h[Primal Batskin Gloves]|h|r.")
-- Not in the game's cache yet: the link's colour still says uncommon.
fire("CHAT_MSG_LOOT", "You receive loot: |cff1eff00|Hitem:3604::::::::|h[Bandolier of the Night Watch]|h|r.")
fire("CHAT_MSG_LOOT", "Jaina receives loot: |cffffffff|Hitem:2589::::::::|h[Linen Cloth]|h|r.")
fire("CHAT_MSG_COMBAT_XP_GAIN", "Kobold Miner dies, you gain 85 experience.")
fire("CHAT_MSG_COMBAT_XP_GAIN", "Kobold Tunneler dies, you gain 90 experience. (+45 exp Rested bonus)")
fire("CHAT_MSG_COMBAT_XP_GAIN", "You gain 300 experience.")
fire("PLAYER_DEAD")
ZONE = "Westfall"; fire("ZONE_CHANGED_NEW_AREA"); fire("ZONE_CHANGED_NEW_AREA")
NOW = NOW + 5400
local s = cur()
io.write(("xp %d levels %d->%d gained %d spent %d kills %d deaths %d zones %s\n"):format(
  s.xp, s.startLevel, s.level, s.gained, s.spent, s.kills, s.deaths, table.concat(s.zones, ",")))
assert(s.xp == 650 and s.startLevel == 20 and s.level == 21, "xp or level")
assert(s.gained == 12000 and s.spent == 2000, "gold")
assert(s.kills == 2 and s.deaths == 1 and #s.zones == 2, "kills, deaths or zones")
assert(s.loot[2589].c == 3 and s.loot[15005].q == 2 and #s.lootOrder == 3, "loot")
assert(s.loot[3604].q == 2 and s.loot[3604].n == "Bandolier of the Night Watch", "uncached loot quality")
-- XP: 175 of it from kills; where the character stands now.
assert(s.killXP == 175, "kill xp " .. tostring(s.killXP))
assert(s.xpNow == 150 and s.xpMax == 1200, "xp now")
assert(s.income.other == 12000 and s.expenses.other == 2000, "gold with no window open")
-- Gold, by the window open when it changed.
fire("MERCHANT_SHOW"); MONEY = 61000; fire("PLAYER_MONEY")
RepairAllItems(); MONEY = 60500; fire("PLAYER_MONEY")
MONEY = 60300; fire("PLAYER_MONEY")
fire("MERCHANT_CLOSED"); NOW = NOW + 10
fire("TRAINER_SHOW"); MONEY = 59300; fire("PLAYER_MONEY"); fire("TRAINER_CLOSED"); NOW = NOW + 10
fire("TAXIMAP_OPENED"); fire("TAXIMAP_CLOSED"); MONEY = 59000; fire("PLAYER_MONEY"); NOW = NOW + 10
fire("LOOT_OPENED"); MONEY = 59050; fire("PLAYER_MONEY"); fire("LOOT_CLOSED"); NOW = NOW + 10
fire("QUEST_COMPLETE"); fire("QUEST_FINISHED"); MONEY = 60250; fire("PLAYER_MONEY"); NOW = NOW + 10
local inc, exp = s.income, s.expenses
io.write(("income vendor %s loot %s quests %s; spent repairs %s vendor %s training %s flights %s\n"):format(
  inc.vendor, inc.loot, inc.quests, exp.repairs, exp.vendor, exp.training, exp.flights))
assert(inc.vendor == 1000 and inc.loot == 50 and inc.quests == 1200, "income by source")
assert(exp.repairs == 500 and exp.vendor == 200 and exp.training == 1000 and exp.flights == 300, "spending by source")
-- Gear: the hat is replaced; the robe stays.
GEAR[1] = 2002; fire("PLAYER_EQUIPMENT_CHANGED", 1, true)
assert(s.gearStart[1].id == 1001 and s.gearNow[1].id == 2002 and s.gearNow[1].n == "Sparkmetal Coif"
  and s.gearNow[1].q == 3 and s.gearNow[1].l == 30, "gear change")
assert(s.gearStart[5].id == 1005 and s.gearNow[5] == nil, "unchanged slot")
-- A dungeon run, with a corpse run in the middle that carries on the same run.
INSTANCE = "The Deadmines"; fire("ZONE_CHANGED_NEW_AREA")
fire("CHAT_MSG_COMBAT_XP_GAIN", "Defias Pirate dies, you gain 120 experience.")
INSTANCE = nil; NOW = NOW + 120; fire("ZONE_CHANGED_NEW_AREA")
INSTANCE = "The Deadmines"; NOW = NOW + 120; fire("ZONE_CHANGED_NEW_AREA")
fire("ENCOUNTER_END", 1, "Edwin VanCleef", 1, 5, 1)
fire("ENCOUNTER_END", 2, "Cookie", 1, 5, 0)
NOW = NOW + 600; INSTANCE = nil; fire("ZONE_CHANGED_NEW_AREA")
local run = s.runs[1]
assert(#s.runs == 1 and run.name == "The Deadmines" and run.kills == 1 and #run.bosses == 1
  and run.bosses[1] == "Edwin VanCleef" and run.out - run.enter == 840, "dungeon run")
io.write(("run %s %ds kills %d bosses %s\n"):format(run.name, run.out - run.enter, run.kills, table.concat(run.bosses, ",")))
io.write(("quest %s xp %s money %s\n"):format(s.quests[1].name, s.quests[1].xp, s.quests[1].money))
for _, id in ipairs(s.lootOrder) do local e = s.loot[id]; io.write(("loot %s x%d q%s icon %s\n"):format(e.n, e.c, tostring(e.q), tostring(e.i))) end
SlashCmdList.TUXFORGE("recap")
for i = #TEXTS - 4, #TEXTS do io.write("recap: ", TEXTS[i], "\n") end
-- /reload: the same session carries on.
local before = s.start
-- At logout the game reports login-time level and no XP: the save keeps
-- what was read while playing.
LEVEL, XP, XPMAX = 20, 0, 0
fire("PLAYER_LOGOUT")
local c = TuxForgeDB.characters["Thrall-Forever"]
assert(c.level == 21 and c.xp == 150 and c.xpMax == 1200, ("logout save: level %s xp %s/%s"):format(c.level, c.xp, c.xpMax))
io.write(("logout save keeps level %d xp %d/%d\n"):format(c.level, c.xp, c.xpMax))
LEVEL, XP, XPMAX = 21, 150, 1200
fire("PLAYER_ENTERING_WORLD", false, true)
assert(cur() == s and cur().start == before, "reload started a new session")
io.write("after reload same session: ", tostring(cur() == s and cur().start == before), "\n")
-- Next login: the last one is kept in history and a new one starts.
NOW = NOW + 3600
fire("PLAYER_ENTERING_WORLD", true, false)
assert(#TuxForgeDB.sessions == 1 and cur().xp == 0 and TuxForgeDB.sessions[1].xp == 650, "next login")
io.write("after next login: history ", #TuxForgeDB.sessions, ", new session xp ", cur().xp, ", old xp ", TuxForgeDB.sessions[1].xp, "\n")
-- A login with nothing done isn't kept, even a long one.
NOW = NOW + 3600
fire("PLAYER_ENTERING_WORLD", true, false)
assert(#TuxForgeDB.sessions == 1, "empty login kept")
io.write("empty login skipped: history ", #TuxForgeDB.sessions, "\n")
-- Level-ups are kept for good, with the time played when known.
local ups = TuxForgeDB.levelUps["Thrall-Forever"]
assert(ups[21] and ups[21].time == 1000000 and ups[21].played == nil, "first level-up")
assert(TuxForgeDB.sessions[1].money == MONEY, "session gold at the end")
-- /played answers 10 seconds into this session: it began at 7200 played.
NOW = NOW + 10
fire("TIME_PLAYED_MSG", 7210, 600)
assert(cur().playedStart == 7200, "played at session start " .. tostring(cur().playedStart))
NOW = NOW + 90
LEVEL = 22; fire("PLAYER_LEVEL_UP", 22)
assert(ups[22].played == 7300 and ups[22].time == NOW, "level-up played " .. tostring(ups[22].played))
-- The same level again (a second event) keeps the first record.
NOW = NOW + 5; fire("PLAYER_LEVEL_UP", 22)
assert(ups[22].played == 7300, "level-up overwritten")
io.write("level-ups: 21 at ", ups[21].time, ", 22 after ", ups[22].played, "s played\n")
