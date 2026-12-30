-- Minimal stand-ins for the WoW API calls the addon makes, so its logic can
-- be run with plain Lua 5.1. See run.sh.
TEXTS = {}; local texts = TEXTS
ALL = {}
REGISTERED = {} -- every event the addon listens for
function obj(name)
  local o = { shown = true, name = name }
  return setmetatable(o, { __index = function(t, k)
    if k == "SetText" then return function(self, s) self.text = s; texts[#texts+1] = s end end
    if k == "GetStringHeight" or k == "GetWidth" or k == "GetHeight" then return function() return 12 end end
    if k == "SetShown" then return function(self, v) self.shown = v end end
    if k == "Show" then return function(self) self.shown = true end end
    if k == "Hide" then return function(self) self.shown = false end end
    if k == "IsVisible" or k == "IsShown" then return function(self) return self.shown end end
    if k == "SetPoint" then return function(self, ...) self.anchor = {...} end end
    if k == "GetFrameLevel" then return function() return 5 end end
    if k == "HookScript" then return function(self, ev, fn) rawset(self, "hook" .. ev, fn) end end
    if k == "GetPoint" then return function() return "CENTER", nil, "CENTER", 10, 20 end end
    if k == "GetCenter" then return function() return 100, 100 end end
    if k == "GetEffectiveScale" then return function() return 1 end end
    if k:match("^Create") then return function(self) local c = obj(k); c.parent = self; ALL[#ALL+1] = c; return c end end
    if k == "SetVertexColor" then return function(self, r, g, b) self.colour = { r, g, b } end end
    if k == "SetTexture" then return function(self, t) self.tex = t end end
    if k == "RegisterEvent" then return function(self, ev) REGISTERED[ev] = true end end
    if k == "SetScript" then return function(self, ev, fn) rawset(self, "on" .. ev, fn) end end
    return function() end
  end })
end
UIParent, Minimap, GameTooltip = obj("UIParent"), obj("Minimap"), obj("GameTooltip")
FRAMES = {}
function CreateFrame(kind, name) local f = obj(name or kind); FRAMES[#FRAMES+1] = f; if name then _G[name] = f end; return f end
BackdropTemplateMixin = {}
function UnitName() return "Thrall" end
function GetRealmName() return "Forever" end
function UnitClass() return CLASSNAME or "Warrior", "WARRIOR", CLASSID or 1 end
function UnitLevel() return LEVEL end
function GetCursorPosition() return 150, 150 end
C_Timer = { After = function(_, fn) fn() end }
C_ClassTalents = { GetActiveConfigID = function() return 7 end }
C_SpecializationInfo = { GetActiveSpecGroup = function() return 1 end, GetNumSpecGroups = function() return 1 end }
HAVE = HAVE or {}
C_Traits = {
  GetConfigInfo = function() return { treeIDs = { 1 } } end,
  GetTreeNodes = function() local t = {} for k in pairs(HAVE) do t[#t+1] = k end t[#t+1] = 999 return t end,
  GetNodeInfo = function(_, node) return { ranksPurchased = HAVE[node] or 0, activeRank = HAVE[node] or 0, currentRank = HAVE[node] or 0 } end,
}
SlashCmdList = {}
function print(...) texts[#texts+1] = table.concat({...}, " ") end
-- Sends an event to every frame the addon made.
function fire(ev, ...) for _, f in ipairs(FRAMES) do if rawget(f, "onOnEvent") then f.onOnEvent(f, ev, ...) end end end
