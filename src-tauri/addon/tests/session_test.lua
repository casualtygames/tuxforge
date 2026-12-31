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
-- The addon must not touch the combat log: this client blocks it.
function CombatLogGetCurrentEventInfo() error("combat log used") end
dofile("ForeverForge.lua")
local function cur() return ForeverForgeDB.sessionNow["Thrall-Forever"] end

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
io.write(("quest %s xp %s money %s\n"):format(s.quests[1].name, s.quests[1].xp, s.quests[1].money))
for _, id in ipairs(s.lootOrder) do local e = s.loot[id]; io.write(("loot %s x%d q%s icon %s\n"):format(e.n, e.c, tostring(e.q), tostring(e.i))) end
SlashCmdList.FOREVERFORGE("recap")
for i = #TEXTS - 4, #TEXTS do io.write("recap: ", TEXTS[i], "\n") end
-- /reload: the same session carries on.
local before = s.start
-- At logout the game reports login-time level and no XP: the save keeps
-- what was read while playing.
LEVEL, XP, XPMAX = 20, 0, 0
fire("PLAYER_LOGOUT")
local c = ForeverForgeDB.characters["Thrall-Forever"]
assert(c.level == 21 and c.xp == 150 and c.xpMax == 1200, ("logout save: level %s xp %s/%s"):format(c.level, c.xp, c.xpMax))
io.write(("logout save keeps level %d xp %d/%d\n"):format(c.level, c.xp, c.xpMax))
LEVEL, XP, XPMAX = 21, 150, 1200
fire("PLAYER_ENTERING_WORLD", false, true)
assert(cur() == s and cur().start == before, "reload started a new session")
io.write("after reload same session: ", tostring(cur() == s and cur().start == before), "\n")
-- Next login: the last one is kept in history and a new one starts.
NOW = NOW + 3600
fire("PLAYER_ENTERING_WORLD", true, false)
assert(#ForeverForgeDB.sessions == 1 and cur().xp == 0 and ForeverForgeDB.sessions[1].xp == 650, "next login")
io.write("after next login: history ", #ForeverForgeDB.sessions, ", new session xp ", cur().xp, ", old xp ", ForeverForgeDB.sessions[1].xp, "\n")
-- A login with nothing done isn't kept, even a long one.
NOW = NOW + 3600
fire("PLAYER_ENTERING_WORLD", true, false)
assert(#ForeverForgeDB.sessions == 1, "empty login kept")
io.write("empty login skipped: history ", #ForeverForgeDB.sessions, "\n")
