-- The TuxForge window: every tab draws with real-looking saved data, the
-- slash commands open it, and search finds items on every character.
dofile("harness.lua")
EventRegistry = { RegisterCallback = function() end }
LEVEL = 30
dofile("Build.lua")
NOW = 2000000
time = function() return NOW end
date = function() return "12:00" end
function GetTime() return 500 end
function UnitXP() return 4000 end
function UnitXPMax() return 20000 end
function GetXPExhaustion() return 6000 end
function GetMoney() return 123456 end
function GetMaxPlayerLevel() return 60 end
function GetRealZoneText() return "Stranglethorn Vale" end
function GetClassInfo(id) return "Warrior", id == 8 and "MAGE" or "WARRIOR", id end
RAID_CLASS_COLORS = { WARRIOR = { r = 0.78, g = 0.61, b = 0.43 }, MAGE = { r = 0.25, g = 0.78, b = 0.92 } }
CLASS_ICON_TCOORDS = { WARRIOR = { 0, 0.25, 0, 0.25 }, MAGE = { 0.25, 0.5, 0, 0.25 } }
ITEM_QUALITY_COLORS = { [1] = { r = 1, g = 1, b = 1 }, [2] = { r = 0.12, g = 1, b = 0 } }
UISpecialFrames = {}
-- Transmute known and cooling down for another hour.
function IsPlayerSpell(id) return id == 17187 end
function GetSpellCooldown(id) if id == 17187 then return 100, 3600 + 400 end end

local ns = {}
assert(loadfile("TuxForge.lua"))("TuxForge", ns)
assert(loadfile("UI.lua"))("TuxForge", ns)
assert(ns.toggle and ns.show and ns.open, "the window's functions are shared")
assert(UISpecialFrames[1] == "TuxForgeWindow", "Escape closes the window")
assert(SLASH_TUXFORGE3 == "/tf", "/tf is a command too")

fire("ADDON_LOADED", "TuxForge")
fire("PLAYER_ENTERING_WORLD", true, false)

local chars = TuxForgeDB.characters
assert(chars["Thrall-Forever"], "this character is saved at login")
assert(chars["Thrall-Forever"].cooldowns.Transmute == NOW + 3600, "cooldowns are saved: " .. tostring(chars["Thrall-Forever"].cooldowns.Transmute))
chars["Thrall-Forever"].bags = { [2589] = { n = "Linen Cloth", q = 1, i = 132889, c = 20 } }
chars["Thrall-Forever"].professions = { { name = "Alchemy", level = 150, max = 225 } }
chars["Jaina-Forever"] = {
  name = "Jaina", realm = "Forever", classID = 8, className = "Mage", level = 52, xp = 1000, xpMax = 100000,
  rested = 0, resting = true, loggedOut = true, time = NOW - 8 * 3600, money = 50000, maxLevel = 60,
  bank = { [2589] = { n = "Linen Cloth", q = 1, i = 132889, c = 40 } },
  equipped = { [4000] = { n = "Robe of Linen Dreams", q = 2, i = 1, c = 1 } },
  lockouts = { { name = "Scholomance", resetAt = NOW + 90000, killed = 3, encounters = 10 },
    { name = "Old Raid", resetAt = NOW - 5 } },
  cooldowns = { Mooncloth = NOW - 10 },
  professions = { { name = "Tailoring", level = 300, max = 300 } },
}

-- Rested XP of a character not being played counts the time since logout.
local r = ns.restedNow(chars["Jaina-Forever"], NOW)
assert(math.abs(r - 5000) < 1, "8 hours at an inn is 5% of a level: " .. r)

local function shown(needle)
  for _, t in ipairs(TEXTS) do
    if type(t) == "string" and t:find(needle, 1, true) then return true end
  end
  return false
end
local function drawn(tab, ...)
  for i = #TEXTS, 1, -1 do TEXTS[i] = nil end
  ns.show(tab)
  for _, needle in ipairs({ ... }) do assert(shown(needle), tab .. " shows " .. needle) end
  assert(not shown("Couldn't show this tab"), tab .. " drew without an error")
end

SlashCmdList.TUXFORGE("")
assert(TuxForgeWindow.shown, "/tux opens the window")
drawn("overview", "Thrall", "Next talent", "Mooncloth", "XP per hour")
drawn("characters", "Jaina", "Level", "2 characters on this account", "30%", "5%")
drawn("items", "different items", "Type part of an item")
rawset(TuxForgeSearch, "GetText", function() return "linen" end)
drawn("items", "Linen Cloth", "Robe of Linen Dreams", "Thrall")
drawn("professions", "Transmute", "in 1h 0m", "Mooncloth", "Ready", "Tailoring", "150 / 225")
drawn("lockouts", "Scholomance", "3/10 bosses", "resets in 1d 1h")
assert(not shown("Old Raid"), "expired lockouts are left out")
drawn("session", "Time", "Kills")

-- Earlier sessions: listed under this one, and Older opens them.
TuxForgeDB.sessions = { {
  key = "Jaina-Forever", name = "Jaina", start = NOW - 90000, last = NOW - 86400, level = 52, startLevel = 52,
  xp = 5000, gained = 10000, spent = 0, kills = 20, deaths = 0, quests = {}, loot = {}, zones = { "Winterspring" },
  runs = { { name = "Dire Maul", enter = NOW - 89000, kills = 30, bosses = { "Alzzin" } } },
} }
drawn("session", "Earlier sessions", "Jaina", "5000 XP")
ns.tabs.session.go(1)
assert(shown("Earlier session 1 of 1") and shown("Winterspring") and shown("Dire Maul"), "Older opens the earlier session")
assert(not shown("in progress"), "an earlier session's dungeon isn't in progress")
ns.tabs.session.go(-1)
assert(shown("This session"), "Newer comes back to this session")
drawn("talents", "Test Warrior", "Still to take", "First")
drawn("settings", "Minimap button", "Summary in chat")

-- Dying writes where it happened.
fire("PLAYER_DEAD")
local s = TuxForgeDB.sessionNow["Thrall-Forever"]
assert(s.deathLog[1].zone == "Stranglethorn Vale" and s.deathLog[1].level == 30, "deaths are logged")
drawn("session", "Deaths", "Stranglethorn Vale")

-- Slash commands: tabs by name, search, and the talent panel.
assert(ns.open("lockouts") and ns.open("search thorium") and not ns.open("nonsense"))
SlashCmdList.TUXFORGE("")
assert(not TuxForgeWindow.shown, "/tux again closes it")
TuxForgeDB.hidden = false
SlashCmdList.TUXFORGE("panel")
assert(TuxForgeDB.hidden == true, "/tux panel turns the talent panel off")
SlashCmdList.TUXFORGE("summary")
assert(TuxForgeDB.loginSummary == false, "/tux summary turns the login line off")

-- The login line: rested XP, ready cooldowns, the next reset.
TuxForgeDB.loginSummary = nil
for i = #TEXTS, 1, -1 do TEXTS[i] = nil end
fire("PLAYER_ENTERING_WORLD", true, false)
assert(shown("30% of a level rested") and shown("Mooncloth on Jaina ready") and shown("/tux opens TuxForge"), "login summary")
-- Nothing extra is written into the saved characters.
for _, c in pairs(TuxForgeDB.characters) do assert(rawget(c, "key") == nil, "no key saved") end
print("ui: ok")
io.stdout:write("ui: ok\n")
