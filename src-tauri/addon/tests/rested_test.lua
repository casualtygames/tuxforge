-- Rested XP, lockouts and Lua errors: what the addon records for the app.
dofile("harness.lua")
EventRegistry = { RegisterCallback = function() end }
LEVEL = 20
dofile("Build.lua")
NOW = 1000000
time = function() return NOW end
XP, XPMAX = 500, 1000
function UnitXP() return XP end
function UnitXPMax() return XPMAX end
REST, RESTING = 300, true
function GetXPExhaustion() return REST end
function IsResting() return RESTING end
-- One dungeon lockout: name, id, reset in, difficulty, locked, extended,
-- id high bits, raid, players, difficulty name, bosses, bosses killed.
LOCKS = { { "Scarlet Monastery", 77, 3600, 1, true, false, 0, false, 5, "Normal", 4, 2 } }
function GetNumSavedInstances() return #LOCKS end
function GetSavedInstanceInfo(i) return unpack(LOCKS[i]) end
ASKED = 0
function RequestRaidInfo() ASKED = ASKED + 1 end
-- The game's error handler, which the addon must keep calling.
HANDLER = function(msg) SHOWN = msg end
function geterrorhandler() return HANDLER end
function seterrorhandler(f) HANDLER = f end
function debugstack() return '[string "@Interface/AddOns/Broken/Broken.lua"]:12: in function <Broken.lua:10>' end
function GetAddOnMetadata(addon, field) if addon == "Broken" and field == "Version" then return "1.2" end end
dofile("TuxForge.lua")

-- Errors before the saved data loads are kept for it.
local BROKEN = "Interface/AddOns/Broken/Broken.lua:12: attempt to index a nil value"
HANDLER(BROKEN)
assert(SHOWN == BROKEN, "the game's handler wasn't called")
-- The saved data arrives, with an error from long ago and the character
-- as it logged out 8 hours ago, resting.
TuxForgeDB = {
  errors = { { message = "old", count = 1, first = 1, last = NOW - 40 * 86400 } },
  characters = { ["Thrall-Forever"] = { level = 20, xpMax = 1000, rested = 100, resting = true, time = NOW - 8 * 3600, loggedOut = true } },
}
fire("ADDON_LOADED", "TuxForge")
local errors = TuxForgeDB.errors
assert(#errors == 1, "errors: " .. #errors)
local e = errors[1]
assert(e.message == BROKEN and e.addon == "Broken" and e.version == "1.2" and e.count == 1, "early error")
assert(e.stack and e.stack:find("Broken.lua"), "no stack")
NOW = NOW + 60
HANDLER(BROKEN); HANDLER(BROKEN)
assert(#errors == 1 and e.count == 3 and e.last == NOW, "repeat count " .. e.count)
fire("ADDON_ACTION_BLOCKED", "Other", "CastSpellByName()")
assert(#errors == 2 and errors[2].addon == "Other" and errors[2].message:find("CastSpellByName"), "blocked action")
-- At most 50 errors: the least recently seen goes.
for i = 1, 60 do NOW = NOW + 1; HANDLER("Interface/AddOns/Spam/Spam.lua:" .. i .. ": oops") end
assert(#errors == 50, "kept " .. #errors)
for _, x in ipairs(errors) do assert(x.message ~= BROKEN, "oldest error kept") end
io.write("errors: ", #errors, " kept, repeats counted, blocked actions recorded\n")

-- Login: the rest gained while away is checked against the logout.
fire("PLAYER_ENTERING_WORLD", true, false)
local c = TuxForgeDB.characters["Thrall-Forever"]
local check = c.restedChecks and c.restedChecks[1]
assert(check and check.before == 100 and check.after == 300 and check.resting == true, "rested check")
assert(check.away == 8 * 3600 + 60 + 60, "away " .. tostring(check.away))
assert(not c.loggedOut, "a login save marked as logout")
assert(ASKED >= 1, "lockouts not asked for")
fire("UPDATE_INSTANCE_INFO")
-- Playing uses up rest and leaves the inn; at logout the game reports
-- rest as of login.
REST = 150; fire("PLAYER_XP_UPDATE", "player")
RESTING = false; fire("PLAYER_UPDATE_RESTING")
REST, RESTING = 300, true
fire("PLAYER_LOGOUT")
c = TuxForgeDB.characters["Thrall-Forever"]
assert(c.rested == 150 and c.resting == false and c.loggedOut == true, "logout rested " .. tostring(c.rested))
assert(#c.restedChecks == 1, "rested checks carried over")
local lock = c.lockouts and c.lockouts[1]
assert(lock and lock.name == "Scarlet Monastery" and lock.resetAt == NOW + 3600 and lock.killed == 2 and lock.encounters == 4, "lockout")
-- A /reload isn't a logout: no check against it at the next login.
fire("PLAYER_ENTERING_WORLD", false, true)
assert(#TuxForgeDB.characters["Thrall-Forever"].restedChecks == 1, "checked after a reload")
io.write("rested: ", c.rested, " at logout, check ", check.before, " -> ", check.after, "; lockout ", lock.name, "\n")
