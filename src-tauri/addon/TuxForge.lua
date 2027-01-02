-- TuxForge: follow the talent build chosen in the TuxForge app.
-- The app writes the plan to Build.lua; this file only reads your talents
-- and shows what to take next. It never learns or changes talents itself.
-- UI.lua is the TuxForge window; the two share `ns`.

local _, ns = ...
ns = ns or {}

local plan -- the build this character follows in its active spec, from TuxForgeBuilds
local planSpec = 1 -- which talents it's for: 1 the game's Primary, 2 its Secondary
local upcomingPoint -- the next planned point, whether or not it can be taken yet
local canSpend = false -- the panel only shows while this is true
local placeGlow -- defined with the talent window glow below
local placeList -- defined with the list beside the talent window below
local remaining = {} -- every planned point not taken yet, in order
local unspentNow, levelNow = 0, 1
local counted = false -- remaining is filled in for the current plan
local schedule -- recounts shortly after a change
local SHOWN = 4 -- upcoming points listed
local FIRST_LEVEL = 10

TuxForgeDB = TuxForgeDB or {}

local frame = CreateFrame("Frame", "TuxForgeFrame", UIParent, BackdropTemplateMixin and "BackdropTemplate" or nil)
frame:SetSize(280, 60)
frame:SetFrameStrata("MEDIUM")
frame:SetClampedToScreen(true)
frame:SetMovable(true)
frame:EnableMouse(true)
frame:RegisterForDrag("LeftButton")
if frame.SetBackdrop then
  frame:SetBackdrop({
    bgFile = "Interface\\Tooltips\\UI-Tooltip-Background",
    edgeFile = "Interface\\Tooltips\\UI-Tooltip-Border",
    tile = true, tileSize = 16, edgeSize = 14,
    insets = { left = 3, right = 3, top = 3, bottom = 3 },
  })
  frame:SetBackdropColor(0.05, 0.06, 0.12, 0.9)
  frame:SetBackdropBorderColor(0.4, 0.42, 0.5, 1)
end

local title = frame:CreateFontString(nil, "OVERLAY", "GameFontNormal")
title:SetPoint("TOPLEFT", 10, -8)
title:SetPoint("RIGHT", -10, 0)
title:SetJustifyH("LEFT")

local status = frame:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
status:SetPoint("TOPLEFT", title, "BOTTOMLEFT", 0, -3)
status:SetPoint("RIGHT", -10, 0)
status:SetJustifyH("LEFT")

-- One planned point: its icon and a line of text, with the talent's
-- tooltip on hover. Used by the panel and by the list beside the talent
-- window.
-- A tall row has a big icon, the talent on one line and its level and tree
-- below.
local function pointRow(parent, width, tall)
  local row = CreateFrame("Frame", nil, parent)
  row:SetSize(width, tall and 44 or 22)
  row:EnableMouse(true)
  row.tall = tall and true or false
  row.icon = row:CreateTexture(nil, "ARTWORK")
  row.icon:SetSize(tall and 38 or 20, tall and 38 or 20)
  row.icon:SetPoint("LEFT")
  row.text = row:CreateFontString(nil, "OVERLAY", "GameFontHighlight")
  row.text:SetPoint("RIGHT")
  row.text:SetJustifyH("LEFT")
  row.text:SetWordWrap(false)
  if tall then
    row.text:SetPoint("BOTTOMLEFT", row.icon, "RIGHT", 8, 1)
    row.detail = row:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
    row.detail:SetPoint("TOPLEFT", row.icon, "RIGHT", 8, -2)
    row.detail:SetPoint("RIGHT")
    row.detail:SetJustifyH("LEFT")
  else
    row.text:SetPoint("LEFT", row.icon, "RIGHT", 6, 0)
  end
  row:SetScript("OnEnter", function(self)
    if not self.point then return end
    GameTooltip:SetOwner(self, "ANCHOR_RIGHT")
    if self.point.spell and self.point.spell > 0 and GameTooltip.SetSpellByID then
      GameTooltip:SetSpellByID(self.point.spell)
    else
      GameTooltip:SetText(self.point.name)
    end
    GameTooltip:AddLine(" ")
    GameTooltip:AddLine(("Planned at level %d, rank %d of %d in %s"):format(
      self.point.level, self.point.rank, self.point.max, self.point.tree), 0.55, 0.77, 1, true)
    GameTooltip:Show()
  end)
  row:SetScript("OnLeave", function() GameTooltip:Hide() end)
  return row
end

-- Fills a row for the n-th point still to take: green once you're high
-- enough and have the points, grey before.
local function fillRow(row, p, n)
  row.point = p
  row.icon:SetTexture(p.icon)
  local ready = levelNow >= p.level and unspentNow >= n
  local color = ready and "|cff1eff00" or "|cffa0a0a0"
  if row.tall then
    row.text:SetText(("%s %d/%d"):format(p.name, p.rank, p.max))
    row.detail:SetText(("%sLevel %d|r  |cff8fc5ff%s|r"):format(color, p.level, p.tree))
  else
    row.text:SetText(("%sLv %d|r  %s %d/%d  |cff8fc5ff%s|r"):format(color, p.level, p.name, p.rank, p.max, p.tree))
  end
  row.icon:SetDesaturated(not ready)
end

local rows = {}
for i = 1, SHOWN do
  local row = pointRow(frame, 260)
  row:SetPoint("TOPLEFT", i == 1 and status or rows[i - 1], "BOTTOMLEFT", 0, i == 1 and -5 or -2)
  rows[i] = row
end

local warning = frame:CreateFontString(nil, "OVERLAY", "GameFontRedSmall")
warning:SetPoint("TOPLEFT", rows[SHOWN], "BOTTOMLEFT", 0, -4)
warning:SetPoint("RIGHT", -10, 0)
warning:SetJustifyH("LEFT")

local function place()
  frame:ClearAllPoints()
  local p = TuxForgeDB.point
  if p then
    frame:SetPoint(p[1], UIParent, p[2], p[3], p[4])
  else
    frame:SetPoint("RIGHT", UIParent, "RIGHT", -40, 80)
  end
end

frame:SetScript("OnDragStart", function(self)
  if not TuxForgeDB.locked then self:StartMoving() end
end)
frame:SetScript("OnDragStop", function(self)
  self:StopMovingOrSizing()
  local point, _, relative, x, y = self:GetPoint()
  TuxForgeDB.point = { point, relative, x, y }
end)

-- Purchased ranks per talent node, and points spent in all, from the
-- character's active talent loadout.
-- While the game's talent window is open, its own working copy of the
-- talents, which includes points clicked but not applied yet. Otherwise the
-- applied talents.
local function talentConfig()
  local spells = _G.PlayerSpellsFrame
  local window = spells and spells.TalentsFrame
  if window and window:IsVisible() and window.GetConfigID then
    local ok, config = pcall(window.GetConfigID, window)
    if ok and config then return config end
  end
  local ok, config = pcall(C_ClassTalents.GetActiveConfigID)
  return ok and config or nil
end

local function talents()
  if not (C_ClassTalents and C_Traits) then return nil end
  local config = talentConfig()
  if not config then return nil end
  local ranks, spent = {}, 0
  local info = C_Traits.GetConfigInfo(config)
  for _, tree in ipairs(info and info.treeIDs or {}) do
    for _, node in ipairs(C_Traits.GetTreeNodes(tree) or {}) do
      local n = C_Traits.GetNodeInfo(config, node)
      -- currentRank counts unapplied points, like the window's rank numbers.
      local r = n and (n.currentRank or n.ranksPurchased or 0) or 0
      if r > 0 then
        ranks[node] = r
        spent = spent + r
      end
    end
  end
  return ranks, spent
end

local SPEC_NAMES = { "Primary", "Secondary" }

-- "Name-Realm", how the app names this character.
local function characterKey()
  local name = UnitName("player")
  if not name then return nil end
  return name .. "-" .. (GetRealmName and GetRealmName() or "")
end

-- The active talents: 1 Primary or 2 Secondary.
local function activeSpec()
  local ok, group = pcall(function()
    return C_SpecializationInfo and C_SpecializationInfo.GetActiveSpecGroup()
  end)
  return (ok and group == 2) and 2 or 1
end

local function dualSpec()
  return GetNumSpecGroups and (GetNumSpecGroups() or 1) > 1
end

-- The build for this character's active spec: its own choice in the app,
-- or else its class's.
local function choosePlan(classID)
  local data = TuxForgeBuilds
  local spec = activeSpec()
  if not (data and data.plans) then return nil, spec end
  local mine = data.characters and data.characters[characterKey() or ""]
  local class = data.classes and data.classes[classID]
  local id = (mine and mine[spec]) or (class and class[spec])
  return id and data.plans[id], spec
end

-- Applied ranks per talent node in a talent config.
local function appliedRanks(config)
  local ranks = {}
  local info = config and C_Traits.GetConfigInfo(config)
  for _, tree in ipairs(info and info.treeIDs or {}) do
    for _, node in ipairs(C_Traits.GetTreeNodes(tree) or {}) do
      local n = C_Traits.GetNodeInfo(config, node)
      local r = n and (n.activeRank or n.ranksPurchased or 0) or 0
      if r > 0 then ranks[node] = r end
    end
  end
  return ranks
end

-- Notes this character's level and talents in the addon's saved settings,
-- which the game writes on logout and /reload. The app reads them to show
-- your characters and how far each is through its build.
-- Calls a game function if it exists, returning nothing if it fails.
local function finish(ok, ...)
  if ok then return ... end
end
local function try(f, ...)
  if type(f) ~= "function" then return end
  return finish(pcall(f, ...))
end

-- Lua errors from any addon, for the app's list of addon errors: each
-- message once, with how often and when it happened. Only recorded here;
-- the game's own error handling carries on as before. Errors before the
-- saved data loads wait in `early`.
local MAX_ERRORS, ERROR_DAYS = 50, 30
local early, errorIndex, inError = {}, nil, false
local dataReady = false
local function addonOf(text)
  return type(text) == "string" and text:match("[Aa][Dd][Dd][Oo][Nn][Ss][/\\]([^/\\:]+)[/\\]") or nil
end
local function storeError(e)
  TuxForgeDB.errors = type(TuxForgeDB.errors) == "table" and TuxForgeDB.errors or {}
  local list = TuxForgeDB.errors
  if not errorIndex then
    errorIndex = {}
    for _, x in ipairs(list) do
      if type(x) == "table" and x.message then errorIndex[x.message] = x end
    end
  end
  local have = errorIndex[e.message]
  if have then
    have.count = (have.count or 1) + (e.count or 1)
    have.last = math.max(have.last or 0, e.last)
    return
  end
  list[#list + 1] = e
  errorIndex[e.message] = e
  if #list > MAX_ERRORS then
    -- Room for the new one: the error seen least recently goes.
    local oldest = 1
    for i, x in ipairs(list) do
      if (x.last or 0) < (list[oldest].last or 0) then oldest = i end
    end
    errorIndex[list[oldest].message] = nil
    table.remove(list, oldest)
  end
end
local function recordError(message, addon)
  if inError then return end
  inError = true
  pcall(function()
    message = tostring(message):sub(1, 600)
    local now = time()
    local have = dataReady and errorIndex and errorIndex[message]
    if have then
      have.count, have.last = (have.count or 1) + 1, now
      return
    end
    local stack = debugstack and try(debugstack, 4, 12, 0) or nil
    if type(stack) == "string" then stack = stack:sub(1, 2000) else stack = nil end
    addon = addon or addonOf(message) or addonOf(stack)
    local meta = (C_AddOns and C_AddOns.GetAddOnMetadata) or GetAddOnMetadata
    local e = { message = message, stack = stack, addon = addon, count = 1, first = now, last = now }
    if addon and meta then e.version = (try(meta, addon, "Version")) end
    if dataReady then storeError(e) elseif #early < MAX_ERRORS then early[#early + 1] = e end
  end)
  inError = false
end
-- Once the saved data is in: the early errors join it, and errors not seen
-- for a month are let go.
local function errorsReady()
  dataReady = true
  local list = type(TuxForgeDB.errors) == "table" and TuxForgeDB.errors or {}
  local keep, cutoff = {}, time() - ERROR_DAYS * 86400
  for _, x in ipairs(list) do
    if type(x) == "table" and x.message and (x.last or 0) >= cutoff then keep[#keep + 1] = x end
  end
  TuxForgeDB.errors, errorIndex = keep, nil
  for _, e in ipairs(early) do pcall(storeError, e) end
  early = {}
end
if seterrorhandler and geterrorhandler then
  local previous = geterrorhandler()
  seterrorhandler(function(message, ...)
    recordError(message)
    if previous then return previous(message, ...) end
  end)
end

-- What a character carries, by item ID: { n = name, q = quality, i = icon
-- file ID, c = count }. Read only, like everything the addon records.
local links = {}
local function addItem(into, id, link, icon, quality, count)
  if not id then return end
  if link then links[id] = link end
  local item = into[id]
  if not item then
    item = { n = link and link:match("%[(.-)%]"), q = quality, i = icon, c = 0 }
    into[id] = item
  end
  item.c = item.c + (count or 1)
end
local function slots(bag)
  return (C_Container and C_Container.GetContainerNumSlots and try(C_Container.GetContainerNumSlots, bag))
    or (try(GetContainerNumSlots, bag)) or 0
end
local function addBag(into, bag)
  for slot = 1, slots(bag) do
    if C_Container and C_Container.GetContainerItemInfo then
      local info = try(C_Container.GetContainerItemInfo, bag, slot)
      if type(info) == "table" then
        addItem(into, info.itemID, info.hyperlink, info.iconFileID, info.quality, info.stackCount)
      end
    else
      local icon, count, _, quality, _, _, link, _, _, id = try(GetContainerItemInfo, bag, slot)
      addItem(into, id, link, icon, quality, count)
    end
  end
end
local function bags()
  -- The backpack always has slots: none means the bags can't be read now.
  if slots(0) == 0 then return end
  local items = {}
  for bag = 0, NUM_BAG_SLOTS or 4 do addBag(items, bag) end
  -- The keyring, where the client has one.
  if HasKey and try(HasKey) then addBag(items, KEYRING_CONTAINER or -2) end
  return items
end
local function equipped()
  local items = {}
  for slot = 1, 19 do
    local id = try(GetInventoryItemID, "player", slot)
    if id then
      addItem(items, id, (try(GetInventoryItemLink, "player", slot)),
        (try(GetInventoryItemTexture, "player", slot)), (try(GetInventoryItemQuality, "player", slot)), 1)
    end
  end
  return items
end
-- What the bags and gear held the last time they could be read. By the
-- time the game says it's logging out they read as empty, so that save
-- uses these.
local bagItems, gearItems
local function scanBags()
  local b = bags()
  if b then bagItems = b end
end
local function scanGear()
  gearItems = equipped()
end
-- The bank can only be read while it's open: keep what it held then.
local bankOpen, bankItems = false, nil
local function scanBank()
  if not bankOpen then return end
  local items = {}
  addBag(items, BANK_CONTAINER or -1)
  local first = (NUM_BAG_SLOTS or 4) + 1
  for bag = first, first + (NUM_BANKBAGSLOTS or 7) - 1 do addBag(items, bag) end
  bankItems = items
end

-- Each item's tooltip as the game shows it, read once from a hidden
-- tooltip and shared by all characters: TuxForgeDB.items[id] =
-- { v = sell price in copper, lines = { { t = left text, c = colour,
-- rt = right text, rc = colour }, ... } }.
local scanner
local function hex(r, g, b)
  return ("%02x%02x%02x"):format(math.floor((r or 1) * 255 + 0.5), math.floor((g or 1) * 255 + 0.5), math.floor((b or 1) * 255 + 0.5))
end
-- Lines other addons add to every tooltip (item counts per character and
-- the like) and the sell price, which is kept as a number instead.
local function foreign(t)
  return t and (t:find("|A:", 1, true) or t:find("^Sell Price"))
end
local function keep(lines, t, c, rt, rc)
  if (t or rt) and not foreign(t) then
    lines[#lines + 1] = { t = t, c = c, rt = rt ~= "" and rt or nil, rc = rt and rt ~= "" and rc or nil }
  end
end
local function colour(c)
  if type(c) == "table" then return hex(c.r, c.g, c.b) end
end
local SELL_PRICE = Enum and Enum.TooltipDataLineType and Enum.TooltipDataLineType.SellPrice or 11
local function describe(link)
  local lines = {}
  -- The game's own tooltip data: no other addon's lines in it.
  local data = C_TooltipInfo and C_TooltipInfo.GetHyperlink and try(C_TooltipInfo.GetHyperlink, link)
  if type(data) == "table" and type(data.lines) == "table" and data.lines[1] then
    for _, l in ipairs(data.lines) do
      if l.type ~= SELL_PRICE then
        keep(lines, l.leftText, colour(l.leftColor), l.rightText, colour(l.rightColor))
      end
    end
  else
    if not scanner then
      scanner = CreateFrame("GameTooltip", "TuxForgeScanTip", nil, "GameTooltipTemplate")
    end
    scanner:SetOwner(UIParent, "ANCHOR_NONE")
    scanner:ClearLines()
    scanner:SetHyperlink(link)
    for i = 1, math.min(scanner:NumLines() or 0, 40) do
      local left, right = _G["TuxForgeScanTipTextLeft" .. i], _G["TuxForgeScanTipTextRight" .. i]
      local rt = right and right:IsShown() and right:GetText() or nil
      keep(lines, left and left:GetText(), left and hex(left:GetTextColor()), rt, rt and hex(right:GetTextColor()))
    end
    scanner:Hide()
  end
  -- Not loaded from the server yet: try again next time.
  if not lines[1] or not lines[1].t or lines[1].t:find("Retrieving") then return end
  return lines
end
local function describeItems()
  TuxForgeDB.items = TuxForgeDB.items or {}
  local known = TuxForgeDB.items
  for id, link in pairs(links) do
    -- f: how the tooltip was read; older reads are read again.
    if not known[id] or known[id].f ~= 2 then
      local lines = (try(describe, link))
      if lines then known[id] = { f = 2, lines = lines, v = (select(11, try(GetItemInfo, link))) } end
    end
  end
  -- Forget items no character has any more.
  local held = {}
  for _, c in pairs(TuxForgeDB.characters or {}) do
    for _, place in ipairs({ "bags", "bank", "equipped" }) do
      for id in pairs(type(c[place]) == "table" and c[place] or {}) do held[id] = true end
    end
  end
  for id in pairs(known) do
    if not held[id] then known[id] = nil end
  end
end

-- The character sheet's numbers, with gear and buffs as they were.
local function round(n)
  if type(n) == "number" then return math.floor(n * 100 + 0.5) / 100 end
end
local function best(f, from, to)
  local top
  for school = from, to do
    local v = try(f, school)
    if type(v) == "number" and (not top or v > top) then top = v end
  end
  return top
end
local function stats()
  local s = {}
  for i, name in ipairs({ "strength", "agility", "stamina", "intellect", "spirit" }) do
    s[name] = select(2, try(UnitStat, "player", i))
  end
  s.health = try(UnitHealthMax, "player")
  s.power = try(UnitPowerMax, "player")
  s.powerType = select(2, try(UnitPowerType, "player"))
  s.armor = select(2, try(UnitArmor, "player"))
  local base, plus, minus = try(UnitAttackPower, "player")
  if base then s.attackPower = base + (plus or 0) + (minus or 0) end
  base, plus, minus = try(UnitRangedAttackPower, "player")
  if base and base > 0 then s.rangedAttackPower = base + (plus or 0) + (minus or 0) end
  local low, high = try(UnitDamage, "player")
  s.damageLow, s.damageHigh = round(low), round(high)
  s.speed = round((try(UnitAttackSpeed, "player")))
  s.crit = round((try(GetCritChance)))
  s.rangedCrit = round((try(GetRangedCritChance)))
  s.spellCrit = round(best(GetSpellCritChance, 2, 7))
  s.spellPower = best(GetSpellBonusDamage, 2, 7)
  s.healing = try(GetSpellBonusHealing)
  s.hit = round((try(GetHitModifier)))
  s.spellHit = round((try(GetSpellHitModifier)))
  s.dodge = round((try(GetDodgeChance)))
  s.parry = round((try(GetParryChance)))
  s.block = round((try(GetBlockChance)))
  for i, name in ipairs({ "fire", "nature", "frost", "shadow", "arcane" }) do
    s[name] = select(2, try(UnitResistance, "player", i + 1))
  end
  if s.health then return s end
end

-- Professions and their skill levels.
local function professions()
  local list = {}
  if GetProfessions and GetProfessionInfo then
    local ids = { try(GetProfessions) }
    for i = 1, 6 do
      if ids[i] then
        local name, _, level, max = try(GetProfessionInfo, ids[i])
        if name then list[#list + 1] = { name = name, level = level, max = max } end
      end
    end
  elseif GetNumSkillLines and GetSkillLineInfo then
    local section
    for i = 1, (try(GetNumSkillLines) or 0) do
      local name, header, _, level, _, _, max = try(GetSkillLineInfo, i)
      if header then
        section = name
      elseif name and (section == PROFESSIONS_PROFESSIONS or section == "Professions"
          or section == "Secondary Skills" or section == SECONDARY_SKILLS) then
        list[#list + 1] = { name = name, level = level, max = max }
      end
    end
  end
  return list
end
local statsNow, professionsNow
local function scanStats(old)
  statsNow = (try(stats)) or statsNow
  local p = try(professions)
  -- None at all while the skill list can't be read: keep the last.
  if p and (p[1] or (GetNumSkillLines and (try(GetNumSkillLines) or 0) > 0)) then professionsNow = p end
  pcall(trackProfessions, professionsNow)
end

-- Time played, asked for once a session without the chat lines /played
-- prints.
local playedTotal, playedLevel, playedAt, quieted
-- Seconds played in all, now: the last /played answer plus the time since.
local function playedNow()
  if type(playedTotal) ~= "number" or not playedAt then return nil end
  return playedTotal + (time() - playedAt)
end
local function quietPlayed(on)
  if on and not quieted then
    quieted = {}
    if type(ChatFrame_DisplayTimePlayed) == "function" then
      quieted.global = ChatFrame_DisplayTimePlayed
      ChatFrame_DisplayTimePlayed = function() end
    end
    if ChatFrameUtil and type(ChatFrameUtil.DisplayTimePlayed) == "function" then
      quieted.util = ChatFrameUtil.DisplayTimePlayed
      ChatFrameUtil.DisplayTimePlayed = function() end
    end
  elseif not on and quieted then
    if quieted.global then ChatFrame_DisplayTimePlayed = quieted.global end
    if quieted.util then ChatFrameUtil.DisplayTimePlayed = quieted.util end
    quieted = nil
  end
end

-- Play sessions, for the app's recaps: what happened between logging in
-- and logging out. The current one lives in TuxForgeDB.sessionNow[key]
-- and is updated as things happen, so a /reload carries on with it. The
-- next login moves it to TuxForgeDB.sessions, which keeps the latest
-- MAX_SESSIONS of all characters.
local MAX_SESSIONS = 200
local session
local xpSeen, maxSeen

local function finishSession(old)
  if type(old) ~= "table" or not old.start then return end
  -- Skip logins where nothing happened, however long they were.
  local happened = (old.xp or 0) > 0 or (old.gained or 0) > 0 or (old.spent or 0) > 0
    or (old.kills or 0) > 0 or (old.deaths or 0) > 0
    or (old.level or 0) > (old.startLevel or old.level or 0)
    or next(old.quests or {}) or next(old.loot or {})
  if not happened then return end
  TuxForgeDB.sessions = TuxForgeDB.sessions or {}
  local list = TuxForgeDB.sessions
  list[#list + 1] = old
  while #list > MAX_SESSIONS do table.remove(list, 1) end
end

local function newSession(key)
  local className, _, classID = UnitClass("player")
  local level = UnitLevel("player")
  return {
    key = key, name = UnitName("player"), realm = GetRealmName and GetRealmName() or "",
    classID = classID, className = className,
    start = time(), last = time(), startLevel = level, level = level,
    xp = 0, killXP = 0, gained = 0, spent = 0, kills = 0, deaths = 0,
    quests = {}, loot = {}, zones = {}, profStart = {}, prof = {},
    income = {}, expenses = {}, gearStart = {}, gearNow = {}, runs = {},
  }
end

local function addZone()
  if not session then return end
  local zone = try(GetRealZoneText)
  if type(zone) ~= "string" or zone == "" then return end
  for _, z in ipairs(session.zones) do if z == zone then return end end
  if #session.zones < 40 then session.zones[#session.zones + 1] = zone end
end

-- Where gold came from and went, told by the window that was open when it
-- changed (or had just closed: a flight is paid as the map closes).
local openNow, closedAt, repairAt = {}, {}, nil
local WINDOWS = {
  MERCHANT_SHOW = { "vendor", true }, MERCHANT_CLOSED = { "vendor", false },
  TRAINER_SHOW = { "training", true }, TRAINER_CLOSED = { "training", false },
  TAXIMAP_OPENED = { "flights", true }, TAXIMAP_CLOSED = { "flights", false },
  MAIL_SHOW = { "mail", true }, MAIL_CLOSED = { "mail", false },
  AUCTION_HOUSE_SHOW = { "auction", true }, AUCTION_HOUSE_CLOSED = { "auction", false },
  TRADE_SHOW = { "trade", true }, TRADE_CLOSED = { "trade", false },
  LOOT_OPENED = { "loot", true }, LOOT_CLOSED = { "loot", false },
  QUEST_COMPLETE = { "quests", true }, QUEST_FINISHED = { "quests", false },
}
local function window(event)
  local w = WINDOWS[event]
  if not w then return end
  openNow[w[1]] = w[2] or nil
  if not w[2] then closedAt[w[1]] = time() end
end
if hooksecurefunc then
  pcall(hooksecurefunc, "RepairAllItems", function() repairAt = time() end)
end
-- An open window first, else one closed in the last few seconds.
local MONEY_ORDER = { "quests", "loot", "vendor", "training", "flights", "auction", "mail", "trade" }
local function moneyKind(gain)
  local kind
  for _, k in ipairs(MONEY_ORDER) do
    if openNow[k] then kind = k; break end
  end
  if not kind then
    for _, k in ipairs(MONEY_ORDER) do
      if closedAt[k] and time() - closedAt[k] <= 3 then kind = k; break end
    end
  end
  if kind == "vendor" and not gain and repairAt and time() - repairAt <= 3 then
    repairAt = nil
    return "repairs"
  end
  return kind or "other"
end
local function addTo(list, kind, n)
  list[kind] = (list[kind] or 0) + n
end

-- Gold, read while playing. At logout the game reports 0, so that save
-- keeps the last reading. Changes count towards the session.
local moneyNow
local function scanMoney()
  local m = try(GetMoney)
  if type(m) ~= "number" then return end
  -- Right after login gold can read 0 before it arrives; that's no income.
  local settling = moneyNow == 0 and session and time() - session.start < 15
  if session and moneyNow and m ~= moneyNow and not settling then
    session.income = session.income or {}
    session.expenses = session.expenses or {}
    if m > moneyNow then
      session.gained = session.gained + (m - moneyNow)
      addTo(session.income, moneyKind(true), m - moneyNow)
    else
      session.spent = session.spent + (moneyNow - m)
      addTo(session.expenses, moneyKind(false), moneyNow - m)
    end
    session.last = time()
  end
  moneyNow = m
  -- Gold at the end of the session, for the app's gold over time.
  if session then session.money = m end
end

-- XP gained, from one reading to the next. A reading lower than the last
-- means a level went by: the rest of that level counts too.
local function trackXP()
  if not session then return end
  local xp, max = try(UnitXP, "player"), try(UnitXPMax, "player")
  if type(xp) ~= "number" then return end
  if xpSeen then
    if xp >= xpSeen then
      session.xp = session.xp + (xp - xpSeen)
    elseif maxSeen then
      session.xp = session.xp + (maxSeen - xpSeen) + xp
    end
  end
  xpSeen, maxSeen = xp, max
  -- Where the character stands, for time to the next level.
  session.xpNow, session.xpMax = xp, max
  session.level = math.max(session.level or 0, UnitLevel("player") or 0)
  session.last = time()
end

-- Starts this character's session at login, or carries on with it after a
-- /reload or a loading screen.
local function startSession(isLogin)
  local key = characterKey()
  if not key then return end
  TuxForgeDB.sessionNow = TuxForgeDB.sessionNow or {}
  local current = TuxForgeDB.sessionNow[key]
  if session and not isLogin then return end
  if isLogin or type(current) ~= "table" then
    finishSession(current)
    current = newSession(key)
    TuxForgeDB.sessionNow[key] = current
  end
  session = current
  xpSeen, maxSeen = try(UnitXP, "player"), try(UnitXPMax, "player")
  session.xpNow, session.xpMax = xpSeen, maxSeen
  pcall(scanMoney)
  addZone()
end

-- Gear: what each slot held at login and what it holds now. Shirt and
-- tabard don't count. An item is { id, n = name, q = quality, i = icon,
-- l = item level }; false is an empty slot.
local GEAR_SLOTS = { 1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18 }
local function slotItem(slot)
  local id = try(GetInventoryItemID, "player", slot)
  if not id then return false end
  local link = try(GetInventoryItemLink, "player", slot)
  local level = link and GetDetailedItemLevelInfo and try(GetDetailedItemLevelInfo, link)
  return { id = id, n = link and link:match("%[(.-)%]"), q = (try(GetInventoryItemQuality, "player", slot)),
    i = (try(GetInventoryItemTexture, "player", slot)), l = type(level) == "number" and level or nil }
end
-- Slots read at login, again a moment later in case the game hadn't
-- loaded them yet. A slot that has changed since keeps its first reading.
local function gearSnapshot()
  if not session then return end
  session.gearStart = session.gearStart or {}
  session.gearNow = session.gearNow or {}
  for _, slot in ipairs(GEAR_SLOTS) do
    if session.gearNow[slot] == nil and not session.gearStart[slot] then
      session.gearStart[slot] = slotItem(slot)
    end
  end
end
local function trackGear(slot)
  if not session or type(slot) ~= "number" or slot == 4 or slot == 19 or slot > 18 then return end
  gearSnapshot()
  session.gearNow[slot] = slotItem(slot)
end

-- Dungeon and raid runs: { name, kind, difficulty, enter, out, kills,
-- bosses }. Coming back in soon after leaving (a corpse run) carries on
-- the same run.
local function trackInstance()
  if not session then return end
  session.runs = session.runs or {}
  local runs = session.runs
  local last = runs[#runs]
  local inside, kind = try(IsInInstance)
  local name, _, _, difficulty = try(GetInstanceInfo)
  if inside and (kind == "party" or kind == "raid") and type(name) == "string" then
    if last and last.name == name and (not last.out or time() - last.out < 900) then
      last.out = nil
    elseif #runs < 50 then
      runs[#runs + 1] = { name = name, kind = kind, difficulty = difficulty, enter = time(), kills = 0, bosses = {} }
    end
  elseif last and not last.out then
    last.out = time()
  end
end
local function openRun()
  local runs = session and session.runs
  local last = runs and runs[#runs]
  if last and not last.out then return last end
end
local function trackBoss(_, name, _, _, success)
  local run = openRun()
  if not run or success ~= 1 or type(name) ~= "string" then return end
  for _, b in ipairs(run.bosses) do if b == name then return end end
  run.bosses[#run.bosses + 1] = name
end

-- Profession levels as they were at the start and are now.
local function trackProfessions(list)
  if not session or type(list) ~= "table" then return end
  for _, p in ipairs(list) do
    if p.name and type(p.level) == "number" then
      if not session.profStart[p.name] then session.profStart[p.name] = p.level end
      session.prof[p.name] = p.level
    end
  end
end

-- "You receive loot: [Linen Cloth]x2." in the game's own words, as patterns.
local function lootPattern(format)
  if type(format) ~= "string" then return end
  local p = format:gsub("([%(%)%.%%%+%-%*%?%[%]%^%$])", "%%%1")
  p = p:gsub("%%%%s", "(.+)"):gsub("%%%%d", "(%%d+)")
  return "^" .. p .. "$"
end
local LOOT = {}
for _, f in ipairs({ LOOT_ITEM_SELF_MULTIPLE or "You receive loot: %sx%d.",
    LOOT_ITEM_PUSHED_SELF_MULTIPLE or "You receive item: %sx%d.",
    LOOT_ITEM_SELF or "You receive loot: %s.",
    LOOT_ITEM_PUSHED_SELF or "You receive item: %s." }) do
  LOOT[#LOOT + 1] = lootPattern(f)
end

-- An item link's colour gives its quality even before the game has the
-- item's details.
local LINK_QUALITY = { ["9d9d9d"] = 0, ["ffffff"] = 1, ["1eff00"] = 2, ["0070dd"] = 3,
  ["a335ee"] = 4, ["ff8000"] = 5, ["e6cc80"] = 6, ["00ccff"] = 7 }
local function linkQuality(link)
  local q = link:match("|cnIQ(%d+):")
  if q then return tonumber(q) end
  local color = link:match("|c%x%x(%x%x%x%x%x%x)")
  return color and LINK_QUALITY[color:lower()]
end

-- Details the game didn't have when the item dropped.
local function fillLoot()
  if not session then return end
  for id, entry in pairs(session.loot) do
    if entry.q == nil or entry.i == nil then
      local name, _, quality, _, _, _, _, _, _, icon = try(GetItemInfo, id)
      if not icon and GetItemInfoInstant then icon = select(5, try(GetItemInfoInstant, id)) end
      entry.n = entry.n or name
      if entry.q == nil then entry.q = quality end
      if entry.i == nil then entry.i = icon end
    end
  end
end

local function trackLoot(text)
  if not session or type(text) ~= "string" then return end
  for _, pattern in ipairs(LOOT) do
    local link, count = text:match(pattern)
    if link then
      local id = tonumber(link:match("item:(%d+)"))
      if not id then return end
      local entry = session.loot[id]
      if not entry then
        if #(session.lootOrder or {}) >= 200 then return end
        local name, _, quality, _, _, _, _, _, _, icon = try(GetItemInfo, link)
        if not icon and GetItemInfoInstant then icon = select(5, try(GetItemInfoInstant, link)) end
        entry = { n = name or link:match("%[(.-)%]"), q = quality or linkQuality(link), i = icon, c = 0 }
        session.loot[id] = entry
        session.lootOrder = session.lootOrder or {}
        session.lootOrder[#session.lootOrder + 1] = id
      end
      entry.c = entry.c + (tonumber(count) or 1)
      session.last = time()
      return
    end
  end
end

local questTitle
local function trackQuest(id, xp, money)
  if not session then return end
  local title = C_QuestLog and C_QuestLog.GetTitleForQuestID and try(C_QuestLog.GetTitleForQuestID, id)
  title = title or questTitle or ("Quest " .. tostring(id))
  questTitle = nil
  if #session.quests < 100 then
    session.quests[#session.quests + 1] = { id = id, name = title, xp = tonumber(xp), money = tonumber(money) }
  end
  session.last = time()
end

-- Kills that gave XP, from "Kobold Miner dies, you gain 85 experience."
-- (the start of the game's COMBATLOG_XPGAIN_FIRSTPERSON string). The
-- combat log itself is reserved for the Blizzard UI on this client:
-- registering for it gets the addon blocked.
local KILL
do
  local format = COMBATLOG_XPGAIN_FIRSTPERSON or "%s dies, you gain %d experience."
  local head = type(format) == "string" and format:match("^(.-)%%d")
  if head and head:find("%%s") then
    KILL = "^" .. head:gsub("([%(%)%.%%%+%-%*%?%[%]%^%$])", "%%%1"):gsub("%%%%s", ".+")
  end
end
local function trackKill(text)
  if not session or not KILL or type(text) ~= "string" then return end
  if text:find(KILL) then
    session.kills = session.kills + 1
    session.killXP = (session.killXP or 0) + (tonumber(text:match(KILL .. "(%d+)")) or 0)
    local run = openRun()
    if run then run.kills = (run.kills or 0) + 1 end
    session.last = time()
  end
end

local lockoutsNow -- filled in by scanLockouts below

-- The session so far, for /tux recap.
local function recap()
  if not session then return "No session yet." end
  local minutes = math.floor((time() - session.start) / 60)
  local quests, items = #session.quests, 0
  for _, e in pairs(session.loot) do items = items + (e.c or 0) end
  local net = session.gained - session.spent
  local lines = {
    ("This session: %dh %02dm"):format(math.floor(minutes / 60), minutes % 60),
    ("Level %d%s · %s XP"):format(session.level,
      session.level > session.startLevel and (" (+%d)"):format(session.level - session.startLevel) or "",
      tostring(session.xp)),
    ("Gold %s%s · earned %s, spent %s"):format(net < 0 and "-" or "+",
      GetCoinTextureString and GetCoinTextureString(math.abs(net)) or tostring(math.abs(net)),
      GetCoinTextureString and GetCoinTextureString(session.gained) or tostring(session.gained),
      GetCoinTextureString and GetCoinTextureString(session.spent) or tostring(session.spent)),
    ("%d quest%s · %d item%s looted · %d kill%s · %d death%s"):format(
      quests, quests == 1 and "" or "s", items, items == 1 and "" or "s",
      session.kills, session.kills == 1 and "" or "s", session.deaths, session.deaths == 1 and "" or "s"),
  }
  for name, now in pairs(session.prof) do
    local was = session.profStart[name]
    if was and now > was then lines[#lines + 1] = ("%s %d → %d"):format(name, was, now) end
  end
  return table.concat(lines, "\n")
end

-- One line in chat at login: rested XP, crafting cooldowns ready on any
-- character, and the next lockout to reset. /tux summary turns it off.
local function loginSummary()
  if TuxForgeDB.loginSummary == false then return end
  local parts = {}
  local maxLevel, xpMax = try(GetMaxPlayerLevel), try(UnitXPMax, "player")
  if not (maxLevel and (UnitLevel("player") or 0) >= maxLevel) and type(xpMax) == "number" and xpMax > 0 then
    local r = try(GetXPExhaustion) or 0
    parts[#parts + 1] = r > 0 and ("|cff8fc5ff%d%% of a level rested|r"):format(math.floor(r / xpMax * 100 + 0.5))
      or "no rested XP"
  end
  local ready = {}
  for _, c in pairs(TuxForgeDB.characters or {}) do
    for name, at in pairs(type(c.cooldowns) == "table" and c.cooldowns or {}) do
      if type(at) == "number" and at <= time() then ready[#ready + 1] = ("%s on %s"):format(name, c.name or "?") end
    end
  end
  if ready[1] then
    table.sort(ready)
    parts[#parts + 1] = "|cff1eff00" .. table.concat(ready, ", ") .. " ready|r"
  end
  local soon
  for _, l in ipairs(lockoutsNow or {}) do
    if l.resetAt and l.resetAt > time() and (not soon or l.resetAt < soon.resetAt) then soon = l end
  end
  if soon then parts[#parts + 1] = ("%s resets in %s"):format(soon.name, ns.duration(soon.resetAt - time())) end
  parts[#parts + 1] = "|cffa0a0a0/tux opens TuxForge|r"
  print("|cffff985bTuxForge|r " .. table.concat(parts, " · "))
end

-- Rested XP and resting as last seen while playing: at logout the game
-- reports them as of login, or not at all.
local restedSeen, restingSeen
local function trackRested()
  local r = try(GetXPExhaustion)
  restedSeen = type(r) == "number" and r or 0
  restingSeen = (try(IsResting)) and true or false
end

-- At login: the rest gained while away, beside what the last logout left,
-- so the app can check its estimate of rested XP against the game's.
local function checkRested()
  local key = characterKey()
  local old = key and TuxForgeDB.characters and TuxForgeDB.characters[key]
  if type(old) ~= "table" or not old.loggedOut or type(old.time) ~= "number" then return end
  if type(old.xpMax) ~= "number" or old.xpMax <= 0 or old.level ~= UnitLevel("player") then return end
  local away = time() - old.time
  if away < 3600 then return end
  local now = try(GetXPExhaustion)
  local checks = type(old.restedChecks) == "table" and old.restedChecks or {}
  checks[#checks + 1] = {
    away = away,
    before = old.rested or 0,
    after = type(now) == "number" and now or 0,
    resting = old.resting and true or false,
    xpMax = old.xpMax,
  }
  while #checks > 10 do table.remove(checks, 1) end
  old.restedChecks = checks
  old.loggedOut = nil
end

-- Dungeon and raid lockouts, with when each resets. The game sends them
-- after RequestRaidInfo, as UPDATE_INSTANCE_INFO.
local function scanLockouts()
  local n = try(GetNumSavedInstances)
  if type(n) ~= "number" then return end
  local list = {}
  for i = 1, n do
    local name, id, reset, _, locked, extended, _, isRaid, players, difficulty, encounters, killed = GetSavedInstanceInfo(i)
    if type(name) == "string" and locked and type(reset) == "number" and reset > 0 then
      list[#list + 1] = {
        name = name, id = id, resetAt = time() + reset, raid = isRaid and true or nil,
        players = players, difficulty = difficulty, encounters = encounters, killed = killed,
        extended = extended and true or nil,
      }
    end
  end
  lockoutsNow = list
end
local function askLockouts()
  if RequestRaidInfo then pcall(RequestRaidInfo) end
end

-- "2d 4h", "5h 20m", "12m": how long until something.
function ns.duration(seconds)
  seconds = math.max(0, math.floor(seconds or 0))
  local d, h, m = math.floor(seconds / 86400), math.floor(seconds % 86400 / 3600), math.floor(seconds % 3600 / 60)
  if d > 0 then return ("%dd %dh"):format(d, h) end
  if h > 0 then return ("%dh %dm"):format(h, m) end
  if m > 0 then return ("%dm"):format(m) end
  return "under a minute"
end

-- A saved character's rested XP now, counting the rest gained since it
-- logged out: 5% of a level per 8 hours at an inn or in a city, a quarter
-- of that elsewhere, up to a level and a half. Nil at max level.
local RESTED_RATE = 0.05 / (8 * 3600)
function ns.restedNow(c, now)
  if type(c) ~= "table" or type(c.xpMax) ~= "number" or c.xpMax <= 0 then return end
  if c.maxLevel and c.level and c.level >= c.maxLevel then return end
  local r = c.rested or 0
  if c.loggedOut and type(c.time) == "number" then
    r = r + math.max(0, (now or time()) - c.time) * (c.resting and RESTED_RATE or RESTED_RATE / 4) * c.xpMax
  end
  return math.min(r, c.xpMax * 1.5)
end

-- Crafting cooldowns: when each is ready again, as a time() (0 is ready
-- now). Transmutes share one cooldown.
local COOLDOWNS = {
  { name = "Transmute", spells = { 11479, 11480, 17187, 17559, 17560, 17561, 17562, 17563, 17564, 17565, 17566, 25146 } },
  { name = "Mooncloth", spells = { 18560 } },
  { name = "Salt Shaker", item = 15846 },
}
local function knows(id)
  return (try(IsPlayerSpell, id)) or (try(IsSpellKnown, id)) or false
end
local function spellCooldown(id)
  if C_Spell and C_Spell.GetSpellCooldown then
    local c = try(C_Spell.GetSpellCooldown, id)
    if type(c) == "table" then return c.startTime, c.duration end
  end
  return try(GetSpellCooldown, id)
end
local function itemCooldown(id)
  if C_Container and C_Container.GetItemCooldown then return try(C_Container.GetItemCooldown, id) end
  return try(GetItemCooldown, id)
end
local function readyAt(start, duration)
  if type(start) ~= "number" or type(duration) ~= "number" or start <= 0 or duration <= 2 then return 0 end
  return math.floor(time() + (start + duration - GetTime()) + 0.5)
end
local cooldownsNow
local function scanCooldowns()
  local found
  for _, c in ipairs(COOLDOWNS) do
    local at
    if c.item then
      if bagItems and bagItems[c.item] then at = readyAt(itemCooldown(c.item)) end
    else
      for _, id in ipairs(c.spells) do
        if knows(id) then at = readyAt(spellCooldown(id)); break end
      end
    end
    if at then
      found = found or {}
      found[c.name] = at
    end
  end
  cooldownsNow = found or cooldownsNow
end

local function saveCharacter(leaving)
  if not (C_Traits and C_ClassTalents) then return end
  local key = characterKey()
  if not key then return end
  local className, _, classID = UnitClass("player")
  local specs = {}
  for group = 1, dualSpec() and 2 or 1 do
    local ok, config = pcall(function()
      return C_SpecializationInfo and C_SpecializationInfo.GetCombatConfigIDForSpecGroup(group)
    end)
    if (not ok or not config) and group == activeSpec() then
      ok, config = pcall(C_ClassTalents.GetActiveConfigID)
    end
    if ok and config then specs[group] = appliedRanks(config) end
  end
  TuxForgeDB.characters = TuxForgeDB.characters or {}
  local old = TuxForgeDB.characters[key] or {}
  if not leaving then
    pcall(scanBags)
    pcall(scanGear)
    pcall(scanStats, old)
    pcall(scanMoney)
    pcall(scanCooldowns)
  end
  pcall(fillLoot)
  local _, ilvl = try(GetAverageItemLevel)
  ilvl = type(ilvl) == "number" and ilvl > 0 and math.floor(ilvl + 0.5) or old.itemLevel
  -- At logout the game reports level, XP and talents as of login, or as
  -- nothing: keep what was read while playing.
  local level, xp, xpMax = UnitLevel("player"), try(UnitXP, "player"), try(UnitXPMax, "player")
  local rested = try(GetXPExhaustion)
  local resting = (try(IsResting)) and true or false
  if leaving then
    if session and session.key == key then level = math.max(level or 0, session.level or 0) end
    if xpSeen and maxSeen and maxSeen > 0 then xp, xpMax = xpSeen, maxSeen end
    if not xpMax or xpMax == 0 then xp, xpMax = old.xp, old.xpMax end
    if restedSeen then rested = restedSeen end
    if restingSeen ~= nil then resting = restingSeen end
    rested = rested or old.rested
    if not next(specs) then specs = old.specs or specs end
  end
  TuxForgeDB.characters[key] = {
    name = UnitName("player"),
    realm = GetRealmName and GetRealmName() or "",
    classID = classID,
    className = className,
    race = (try(UnitRace, "player")),
    guild = (try(GetGuildInfo, "player")),
    level = level,
    spec = activeSpec(),
    specs = specs,
    money = moneyNow or old.money,
    xp = xp,
    xpMax = xpMax,
    rested = rested,
    resting = resting,
    -- Saved as the character left, so rest from here on is the game's
    -- offline rate; a /reload keeps playing.
    loggedOut = leaving and true or false,
    restedChecks = old.restedChecks,
    lockouts = lockoutsNow or old.lockouts,
    cooldowns = cooldownsNow or old.cooldowns,
    zone = (try(GetRealZoneText)),
    subzone = (try(GetSubZoneText)),
    itemLevel = ilvl,
    professions = professionsNow or old.professions,
    played = playedNow() or old.played,
    maxLevel = (try(GetMaxPlayerLevel)) or old.maxLevel,
    playedLevel = playedLevel or old.playedLevel,
    bags = bagItems or old.bags,
    bank = bankItems or old.bank,
    equipped = gearItems or old.equipped,
    stats = statsNow or old.stats,
    time = time(),
  }
  pcall(describeItems)
end

local function layout(count, hasWarning)
  local height = 8 + title:GetStringHeight() + 3 + status:GetStringHeight() + 10
  for i = 1, SHOWN do
    rows[i]:SetShown(i <= count)
    if i <= count then height = height + 24 end
  end
  warning:SetShown(hasWarning)
  if hasWarning then height = height + warning:GetStringHeight() + 4 end
  frame:SetHeight(height)
end

local function refresh()
  upcomingPoint, canSpend = nil, false
  remaining, counted = {}, false
  if placeGlow then placeGlow() end
  if placeList then placeList() end
  local className, _, classID = UnitClass("player")
  plan, planSpec = choosePlan(classID)
  if not plan or not plan.points then
    plan = nil
    title:SetText("|cffffd100TuxForge|r")
    status:SetText(planSpec == 2
      and "No build chosen for your Secondary talents. Choose one on the Talents page in the app, then /reload."
      or ("No %s build yet. Choose one on the Talents page in the app, then /reload."):format(className or ""))
    layout(0, false)
    return
  end
  title:SetText("|cffffd100TuxForge|r  " .. plan.name
    .. (dualSpec() and ("  |cffa0a0a0(" .. SPEC_NAMES[planSpec] .. ")|r") or ""))
  local ranks, spent = talents()
  if not ranks then
    status:SetText("Talents aren't available yet.")
    layout(0, false)
    return
  end
  -- Walk the plan in order: the n-th point in a talent is done once that
  -- talent has n ranks.
  local taken, followed, upcoming, planned = {}, 0, {}, {}
  for i, p in ipairs(plan.points) do
    taken[p.node] = (taken[p.node] or 0) + 1
    planned[p.node] = taken[p.node]
    p.rank = taken[p.node]
    p.level = FIRST_LEVEL + i - 1
    if (ranks[p.node] or 0) >= p.rank then
      if #upcoming == 0 then followed = i end
    else
      if #upcoming < SHOWN then upcoming[#upcoming + 1] = p end
      remaining[#remaining + 1] = p
    end
  end
  local level = UnitLevel("player")
  local earned = math.max(0, math.min(level, 60) - FIRST_LEVEL + 1)
  local unspent = math.max(0, earned - spent)
  unspentNow, levelNow = unspent, level
  local off = 0
  for node, r in pairs(ranks) do
    off = off + math.max(0, r - (planned[node] or 0))
  end
  if #upcoming == 0 then
    status:SetText(("Build complete: all %d points follow the plan."):format(#plan.points))
  else
    status:SetText(("%d of %d points follow the plan · %s"):format(followed, #plan.points,
      unspent > 0 and ("|cff1eff00%d to spend|r"):format(unspent) or "none to spend"))
  end
  for i, p in ipairs(upcoming) do fillRow(rows[i], p, i) end
  -- The panel only shows while there's a point to spend. The glow always
  -- marks the next talent, grey until a point is available.
  upcomingPoint = upcoming[1]
  canSpend = unspent > 0 and upcomingPoint ~= nil
  counted = true
  placeGlow()
  placeList()
  if off > 0 then
    warning:SetText(("%d point%s spent outside this plan."):format(off, off == 1 and " is" or "s are"))
  end
  layout(#upcoming, off > 0)
end

-- The panel is shown while it's turned on and there's a point to spend.
local function update()
  refresh()
  frame:SetShown(not TuxForgeDB.hidden and canSpend)
end

-- A pulsing glow around the next planned talent in the game's talent
-- window (PlayerSpellsFrame.TalentsFrame). It's our own frame laid over the
-- button; Blizzard's frames aren't changed.
local glow = CreateFrame("Frame", nil, UIParent)
glow:Hide()
glow:SetFrameStrata("HIGH")
-- Cyan, a colour the talent window doesn't use (green means available,
-- gold maxed, grey locked). Grey while there's no point to spend. Two
-- layers for a stronger glow.
local GLOW = { 0.15, 0.85, 1 }
local WAIT = { 0.6, 0.6, 0.6 }
local rings = {}
for i = 1, 2 do
  local ring = glow:CreateTexture(nil, "OVERLAY")
  ring:SetTexture("Interface\\Buttons\\UI-ActionButton-Border")
  ring:SetBlendMode("ADD")
  ring:SetVertexColor(GLOW[1], GLOW[2], GLOW[3])
  ring:SetPoint("CENTER")
  rings[i] = ring
end
-- A bobbing arrow above the talent.
local arrow = glow:CreateTexture(nil, "OVERLAY")
arrow:SetTexture("Interface\\Buttons\\UI-MicroStream-Yellow")
arrow:SetDesaturated(true)
arrow:SetVertexColor(GLOW[1], GLOW[2], GLOW[3])
arrow:SetSize(28, 28)
arrow:SetPoint("BOTTOM", glow, "TOP", 0, 2)

-- The pulse and the bob follow a sine wave, set every frame while the glow
-- is shown. Looping animation groups snap back when they restart, which
-- showed as the arrow jumping.
local clock = 0
glow:SetScript("OnUpdate", function(_, elapsed)
  clock = clock + elapsed
  local wave = (math.sin(clock * 5) + 1) / 2 -- 0..1, about 0.8 cycles a second
  for _, ring in ipairs(rings) do ring:SetAlpha(0.45 + 0.55 * wave) end
  arrow:SetPoint("BOTTOM", glow, "TOP", 0, 2 + 6 * wave)
end)

local function talentsFrame()
  local spells = _G.PlayerSpellsFrame
  local talents = spells and spells.TalentsFrame
  return talents and talents:IsVisible() and talents or nil
end

function placeGlow()
  local talents = talentsFrame()
  local button = talents and upcomingPoint and talents.GetTalentButtonByNodeID
    and talents:GetTalentButtonByNodeID(upcomingPoint.node)
  if not button or not button:IsVisible() then
    glow:Hide()
    return
  end
  local size = math.max(button:GetWidth(), button:GetHeight())
  glow:ClearAllPoints()
  glow:SetPoint("CENTER", button, "CENTER")
  glow:SetSize(size, size)
  glow:SetFrameLevel(button:GetFrameLevel() + 10)
  rings[1]:SetSize(size * 2.1, size * 2.1)
  rings[2]:SetSize(size * 1.8, size * 1.8)
  local c = canSpend and GLOW or WAIT
  for _, ring in ipairs(rings) do ring:SetVertexColor(c[1], c[2], c[3]) end
  arrow:SetVertexColor(c[1], c[2], c[3])
  glow:Show()
end

-- A scrolling list of every talent still to take, docked beside the game's
-- talent window while it's open. Its own frame; Blizzard's aren't changed.
local LIST_WIDTH = 300
local list = CreateFrame("Frame", "TuxForgeList", UIParent, BackdropTemplateMixin and "BackdropTemplate" or nil)
list:Hide()
list:SetWidth(LIST_WIDTH)
list:EnableMouse(true)
if list.SetBackdrop then
  list:SetBackdrop({
    bgFile = "Interface\\Tooltips\\UI-Tooltip-Background",
    edgeFile = "Interface\\Tooltips\\UI-Tooltip-Border",
    tile = true, tileSize = 16, edgeSize = 14,
    insets = { left = 3, right = 3, top = 3, bottom = 3 },
  })
  list:SetBackdropColor(0.05, 0.06, 0.12, 0.95)
  list:SetBackdropBorderColor(0.4, 0.42, 0.5, 1)
end
local listTitle = list:CreateFontString(nil, "OVERLAY", "GameFontNormal")
listTitle:SetPoint("TOPLEFT", 10, -8)
listTitle:SetPoint("RIGHT", -10, 0)
listTitle:SetJustifyH("LEFT")
local listPlan = list:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
listPlan:SetPoint("TOPLEFT", listTitle, "BOTTOMLEFT", 0, -3)
listPlan:SetPoint("RIGHT", -10, 0)
listPlan:SetJustifyH("LEFT")
listPlan:SetWordWrap(false)
local listStatus = list:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
listStatus:SetPoint("TOPLEFT", listPlan, "BOTTOMLEFT", 0, -2)
listStatus:SetPoint("RIGHT", -10, 0)
listStatus:SetJustifyH("LEFT")
local scroll = CreateFrame("ScrollFrame", "TuxForgeListScroll", list, "UIPanelScrollFrameTemplate")
scroll:SetPoint("TOPLEFT", listStatus, "BOTTOMLEFT", -2, -8)
scroll:SetPoint("LEFT", 8, 0)
scroll:SetPoint("BOTTOMRIGHT", -28, 8)
local content = CreateFrame("Frame", nil, scroll)
content:SetSize(LIST_WIDTH - 36, 1)
scroll:SetScrollChild(content)
local listRows = {}

-- Beside the window, on the right while there's room for the list there,
-- else on the left; if neither side has room, the roomier one. Checked
-- while the list is shown, so it follows the window when it's dragged.
local function dock()
  local spells = _G.PlayerSpellsFrame
  if not spells then return end
  local scale = spells:GetEffectiveScale() or 1
  local left = (spells:GetLeft() or 0) * scale
  local right = (spells:GetRight() or 0) * scale
  local screen = (UIParent:GetRight() or 0) * (UIParent:GetEffectiveScale() or 1)
  local need = LIST_WIDTH * scale
  local roomRight, roomLeft = screen - right, left
  local side = (roomRight >= need or roomRight >= roomLeft) and "right" or "left"
  if side == list.side then return end
  list.side = side
  list:ClearAllPoints()
  if side == "right" then
    list:SetPoint("TOPLEFT", spells, "TOPRIGHT", 2, 0)
    list:SetPoint("BOTTOMLEFT", spells, "BOTTOMRIGHT", 2, 0)
  else
    list:SetPoint("TOPRIGHT", spells, "TOPLEFT", -2, 0)
    list:SetPoint("BOTTOMRIGHT", spells, "BOTTOMLEFT", -2, 0)
  end
end
local sinceDock = 0
list:SetScript("OnUpdate", function(_, elapsed)
  sinceDock = sinceDock + elapsed
  if sinceDock < 0.1 then return end
  sinceDock = 0
  dock()
end)

function placeList()
  local talents = talentsFrame()
  local spells = _G.PlayerSpellsFrame
  if not talents or not plan or not counted or not spells or TuxForgeDB.noList then
    list:Hide()
    return
  end
  list:SetFrameStrata(spells:GetFrameStrata() or "HIGH")
  list:SetScale(spells:GetEffectiveScale() / UIParent:GetEffectiveScale())
  list.side = nil
  dock()
  listTitle:SetText("Next talents")
  listPlan:SetText("|cffa0a0a0" .. plan.name .. "|r")
  if #remaining == 0 then
    listStatus:SetText("Build complete.")
  else
    listStatus:SetText(("%d point%s to go · %s"):format(#remaining, #remaining == 1 and "" or "s",
      unspentNow > 0 and ("|cff1eff00%d to spend|r"):format(unspentNow) or "none to spend"))
  end
  for i, p in ipairs(remaining) do
    local row = listRows[i]
    if not row then
      row = pointRow(content, LIST_WIDTH - 36, true)
      row:SetPoint("TOPLEFT", 0, -(i - 1) * 48)
      listRows[i] = row
    end
    fillRow(row, p, i)
    row:Show()
  end
  for i = #remaining + 1, #listRows do listRows[i]:Hide() end
  content:SetHeight(math.max(1, #remaining * 48))
  list:Show()
end

local pending = false
function schedule()
  if pending then return end
  pending = true
  C_Timer.After(0.05, function()
    pending = false
    update()
  end)
end

-- The talent window loads on demand; hook it once it exists.
local hooked = false
local function hookTalents()
  local talents = _G.PlayerSpellsFrame and PlayerSpellsFrame.TalentsFrame
  if hooked or not talents then return end
  hooked = true
  -- Recount on every change the window shows, applied or not.
  talents:HookScript("OnShow", schedule)
  talents:HookScript("OnHide", schedule)
  if EventRegistry then
    EventRegistry:RegisterCallback("TalentFrameBase.ButtonsUpdated", schedule, glow)
    EventRegistry:RegisterCallback("TalentFrameBase.ConfigUpdated", schedule, glow)
  end
end

frame:RegisterEvent("PLAYER_ENTERING_WORLD")
frame:RegisterEvent("PLAYER_LEVEL_UP")
for _, event in ipairs({ "TRAIT_CONFIG_UPDATED", "TRAIT_NODE_CHANGED", "TRAIT_NODE_CHANGED_PARTIAL", "TRAIT_TREE_CURRENCY_INFO_UPDATED", "ACTIVE_COMBAT_CONFIG_CHANGED", "PLAYER_TALENT_UPDATE" }) do
  pcall(frame.RegisterEvent, frame, event)
end
frame:RegisterEvent("ADDON_LOADED")
frame:RegisterEvent("PLAYER_LOGOUT")
pcall(frame.RegisterEvent, frame, "TIME_PLAYED_MSG")
for _, event in ipairs({ "BANKFRAME_OPENED", "BANKFRAME_CLOSED", "PLAYERBANKSLOTS_CHANGED", "BAG_UPDATE_DELAYED", "PLAYER_EQUIPMENT_CHANGED", "SKILL_LINES_CHANGED", "PLAYER_MONEY" }) do
  pcall(frame.RegisterEvent, frame, event)
end
-- Session recaps.
for _, event in ipairs({ "PLAYER_XP_UPDATE", "QUEST_TURNED_IN", "CHAT_MSG_LOOT", "CHAT_MSG_COMBAT_XP_GAIN", "PLAYER_DEAD", "ZONE_CHANGED_NEW_AREA", "ENCOUNTER_END" }) do
  pcall(frame.RegisterEvent, frame, event)
end
for event in pairs(WINDOWS) do pcall(frame.RegisterEvent, frame, event) end
-- Rested XP, lockouts, and addons the game blocked.
for _, event in ipairs({ "UPDATE_EXHAUSTION", "PLAYER_UPDATE_RESTING", "UPDATE_INSTANCE_INFO", "ADDON_ACTION_BLOCKED", "ADDON_ACTION_FORBIDDEN" }) do
  pcall(frame.RegisterEvent, frame, event)
end
local SESSION_EVENTS = {
  CHAT_MSG_COMBAT_XP_GAIN = function(text) trackKill(text) end,
  CHAT_MSG_LOOT = function(text) trackLoot(text) end,
  PLAYER_XP_UPDATE = function() trackXP(); trackRested() end,
  ENCOUNTER_END = function(...)
    trackBoss(...)
    -- A boss kill can start a lockout.
    if C_Timer then C_Timer.After(3, askLockouts) end
  end,
  QUEST_TURNED_IN = function(id, xp, money)
    window("QUEST_FINISHED")
    trackQuest(id, xp, money)
  end,
  PLAYER_DEAD = function()
    if not session then return end
    session.deaths = session.deaths + 1
    session.last = time()
    -- Where and when: the combat log, which would say what did it, is
    -- reserved for the Blizzard UI on this client.
    session.deathLog = session.deathLog or {}
    if #session.deathLog < 50 then
      local run = openRun()
      session.deathLog[#session.deathLog + 1] = {
        time = time(), zone = (try(GetRealZoneText)), subzone = (try(GetSubZoneText)),
        level = UnitLevel("player"), run = run and run.name or nil,
      }
    end
  end,
  ZONE_CHANGED_NEW_AREA = function() addZone(); trackInstance() end,
}
for event in pairs(WINDOWS) do
  SESSION_EVENTS[event] = function()
    if event == "QUEST_COMPLETE" then questTitle = GetTitleText and try(GetTitleText) or nil end
    window(event)
  end
end
local askedPlayed
frame:SetScript("OnEvent", function(_, event, name, extra, third, ...)
  local track = SESSION_EVENTS[event]
  if track then
    pcall(track, name, extra, third, ...)
    return
  end
  if event == "BANKFRAME_OPENED" or event == "BANKFRAME_CLOSED" then
    -- Read once more on close, while the contents are still there.
    if event == "BANKFRAME_OPENED" then bankOpen = true end
    pcall(scanBank)
    if event == "BANKFRAME_CLOSED" then bankOpen = false end
    return
  end
  if event == "PLAYER_MONEY" then
    pcall(scanMoney)
    return
  end
  if event == "UPDATE_EXHAUSTION" or event == "PLAYER_UPDATE_RESTING" then
    pcall(trackRested)
    return
  end
  if event == "UPDATE_INSTANCE_INFO" then
    pcall(scanLockouts)
    return
  end
  if event == "ADDON_ACTION_BLOCKED" or event == "ADDON_ACTION_FORBIDDEN" then
    recordError(("%s tried to call %s, which the game allows only its own interface to use"):format(tostring(name), tostring(extra)), type(name) == "string" and name or nil)
    return
  end
  if event == "PLAYERBANKSLOTS_CHANGED" or event == "BAG_UPDATE_DELAYED" then
    pcall(scanBank)
    if event == "BAG_UPDATE_DELAYED" then pcall(scanBags); pcall(scanCooldowns) end
    return
  end
  if event == "PLAYER_EQUIPMENT_CHANGED" or event == "SKILL_LINES_CHANGED" then
    if event == "PLAYER_EQUIPMENT_CHANGED" then pcall(scanGear); pcall(trackGear, name) end
    pcall(scanStats)
    return
  end
  if event == "TIME_PLAYED_MSG" then
    playedTotal, playedLevel, playedAt = name, extra, time()
    -- Time played when the session began, for the app's leveling charts.
    if session and not session.playedStart and type(name) == "number" then
      session.playedStart = math.max(0, name - (time() - session.start))
    end
    -- Every chat frame gets this event too; put /played back after them.
    if C_Timer then C_Timer.After(1, function() quietPlayed(false) end) else quietPlayed(false) end
    pcall(saveCharacter)
    return
  end
  if event == "ADDON_LOADED" then
    if name == "TuxForge" then errorsReady() end
    if name == "Blizzard_PlayerSpells" then hookTalents() end
    return
  end
  if event == "PLAYER_LOGOUT" then
    if session then session.last = time() end
    pcall(saveCharacter, true)
    return
  end
  if event == "PLAYER_LEVEL_UP" and session and type(name) == "number" then
    session.level = math.max(session.level or 0, name)
  end
  -- When each level was reached, and after how long played, kept for good
  -- (sessions are only kept for a while) for the app's leveling timeline.
  if event == "PLAYER_LEVEL_UP" and type(name) == "number" then
    local key = characterKey()
    if key then
      TuxForgeDB.levelUps = TuxForgeDB.levelUps or {}
      local mine = TuxForgeDB.levelUps[key] or {}
      TuxForgeDB.levelUps[key] = mine
      if not mine[name] then mine[name] = { time = time(), played = playedNow() } end
    end
  end
  if event == "PLAYER_LEVEL_UP" and C_Timer then
    -- The new level's stats arrive a moment later.
    C_Timer.After(2, function() pcall(scanStats) end)
  end
  if event == "PLAYER_ENTERING_WORLD" then
    -- name, extra: isInitialLogin, isReloadingUi. Without them (older
    -- clients) the first one after the addon loads counts as a login.
    local isLogin = name == true or (name == nil and extra == nil and not session)
    -- No window stays open through a loading screen.
    for kind in pairs(openNow) do openNow[kind] = nil end
    pcall(startSession, isLogin)
    pcall(gearSnapshot)
    pcall(trackInstance)
    hookTalents()
    place()
    C_Timer.After(3, function()
      -- Before this login's first save replaces the logout's.
      if isLogin then pcall(checkRested) end
      pcall(trackRested)
      askLockouts()
      pcall(gearSnapshot)
      pcall(saveCharacter)
      -- Once the lockouts have had time to arrive.
      if isLogin then C_Timer.After(4, function() pcall(loginSummary) end) end
      if not askedPlayed and RequestTimePlayed then
        askedPlayed = true
        quietPlayed(true)
        pcall(RequestTimePlayed)
        -- If no answer comes, /played prints again.
        C_Timer.After(10, function() quietPlayed(false) end)
      end
    end)
  end
  schedule()
end)

-- Turns the panel on or off. On, it appears whenever there's a talent
-- point to spend.
local function setShown(show, quiet)
  TuxForgeDB.hidden = not show
  update()
  if quiet then return end
  if not show then
    print("TuxForge: panel off. /tux or the minimap button turns it back on.")
  elseif not plan then
    print(planSpec == 2
      and "TuxForge: no build chosen for your Secondary talents. Choose one on the Talents page in the app, then /reload."
      or ("TuxForge: no %s build yet. Choose one on the Talents page in the app, then /reload."):format(UnitClass("player")))
  elseif not canSpend then
    local p = upcomingPoint
    print("TuxForge: no talent points to spend. The panel appears when you have one"
      .. (p and (" (next: %s at level %d)."):format(p.name, p.level) or "."))
  end
end

local function setLocked(locked, quiet)
  TuxForgeDB.locked = locked
  if quiet then return end
  print("TuxForge: panel " .. (locked and "locked" or "unlocked") .. ".")
end

-- Minimap button: left-click opens the TuxForge window, right-click turns
-- the talent panel on or off, drag moves it around the minimap.
local button = CreateFrame("Button", "TuxForgeMinimapButton", Minimap)
button:SetSize(31, 31)
button:SetFrameStrata("MEDIUM")
button:SetFrameLevel(8)
button:RegisterForClicks("LeftButtonUp", "RightButtonUp")
button:RegisterForDrag("LeftButton")
button:SetHighlightTexture("Interface\\Minimap\\UI-Minimap-ZoomButton-Highlight")
local background = button:CreateTexture(nil, "BACKGROUND")
background:SetSize(20, 20)
background:SetTexture("Interface\\Minimap\\UI-Minimap-Background")
background:SetPoint("TOPLEFT", 7, -5)
local buttonIcon = button:CreateTexture(nil, "ARTWORK")
buttonIcon:SetSize(17, 17)
buttonIcon:SetTexture("Interface\\Icons\\INV_Hammer_20")
buttonIcon:SetTexCoord(0.07, 0.93, 0.07, 0.93)
buttonIcon:SetPoint("TOPLEFT", 7, -6)
local border = button:CreateTexture(nil, "OVERLAY")
border:SetSize(53, 53)
border:SetTexture("Interface\\Minimap\\MiniMap-TrackingBorder")
border:SetPoint("TOPLEFT")

local function placeButton()
  local angle = math.rad(TuxForgeDB.minimapAngle or 200)
  local radius = (Minimap:GetWidth() / 2) + 5
  button:ClearAllPoints()
  button:SetPoint("CENTER", Minimap, "CENTER", math.cos(angle) * radius, math.sin(angle) * radius)
end

button:SetScript("OnDragStart", function(self)
  self:SetScript("OnUpdate", function()
    local x, y = GetCursorPosition()
    local scale = Minimap:GetEffectiveScale()
    local cx, cy = Minimap:GetCenter()
    TuxForgeDB.minimapAngle = math.deg(math.atan2(y / scale - cy, x / scale - cx))
    placeButton()
  end)
end)
button:SetScript("OnDragStop", function(self) self:SetScript("OnUpdate", nil) end)
button:SetScript("OnClick", function(_, mouse)
  if mouse == "RightButton" or not ns.toggle then
    setShown(TuxForgeDB.hidden == true)
  else
    ns.toggle()
  end
end)
button:SetScript("OnEnter", function(self)
  GameTooltip:SetOwner(self, "ANCHOR_LEFT")
  GameTooltip:SetText("TuxForge")
  GameTooltip:AddLine("Your characters, items, lockouts and sessions", 1, 1, 1, true)
  GameTooltip:AddLine("Left-click: open TuxForge", 0.55, 0.77, 1)
  GameTooltip:AddLine("Right-click: turn the talent panel " .. (TuxForgeDB.hidden and "on" or "off"), 0.55, 0.77, 1)
  GameTooltip:AddLine("Drag: move this button", 0.55, 0.77, 1)
  GameTooltip:Show()
end)
button:SetScript("OnLeave", function() GameTooltip:Hide() end)

local login = CreateFrame("Frame")
login:RegisterEvent("PLAYER_LOGIN")
login:SetScript("OnEvent", function()
  placeButton()
  button:SetShown(not TuxForgeDB.minimapHidden)
end)

local HELP = {
  "/tux or /tf — open or close the TuxForge window (every command works with either)",
  "/tux characters, items, professions, lockouts, session, talents, settings — open that tab",
  "/tux search <name> — find an item on all your characters",
  "/tux panel — turn the talent panel on or off (it shows while you have a talent point to spend)",
  "/tux summary — turn the login summary in chat on or off",
  "/tux lock, /tux unlock — stop or allow dragging the panel",
  "/tux minimap — show or hide the minimap button",
  "/tux list — show or hide the list of next talents beside the talent window",
  "/tux recap — what you've done this session so far",
}

SLASH_TUXFORGE1 = "/tuxforge"
SLASH_TUXFORGE2 = "/tux"
SLASH_TUXFORGE3 = "/tf"
SlashCmdList.TUXFORGE = function(msg)
  msg = (msg or ""):lower():match("^%s*(.-)%s*$")
  if msg == "lock" or msg == "unlock" then
    setLocked(msg == "lock")
  elseif msg == "minimap" then
    TuxForgeDB.minimapHidden = not TuxForgeDB.minimapHidden
    button:SetShown(not TuxForgeDB.minimapHidden)
    print("TuxForge: minimap button " .. (TuxForgeDB.minimapHidden and "hidden. /tux minimap brings it back." or "shown."))
  elseif msg == "recap" then
    for line in recap():gmatch("[^\n]+") do print("|cffffd100TuxForge|r " .. line) end
  elseif msg == "list" then
    TuxForgeDB.noList = not TuxForgeDB.noList
    placeList()
    print("TuxForge: talent list " .. (TuxForgeDB.noList and "hidden. /tux list brings it back." or "shown beside the talent window."))
  elseif msg == "summary" then
    TuxForgeDB.loginSummary = TuxForgeDB.loginSummary == false
    print("TuxForge: login summary " .. (TuxForgeDB.loginSummary and "on." or "off."))
  elseif msg == "" and ns.toggle then
    ns.toggle()
  elseif ns.open and ns.open(msg) then
    -- A tab, or a search.
  elseif msg == "" or msg == "panel" or msg == "show" or msg == "hide" or msg == "toggle" then
    setShown(msg == "show" or (msg ~= "hide" and TuxForgeDB.hidden == true))
  else
    print("|cffffd100TuxForge|r commands:")
    for _, line in ipairs(HELP) do print("  " .. line) end
  end
end

-- What UI.lua, the TuxForge window, reads and changes.
ns.key = characterKey
ns.save = function() pcall(saveCharacter) end
ns.session = function() return session end
ns.recap = recap
ns.played = function()
  return playedNow(), (type(playedLevel) == "number" and playedAt) and playedLevel + (time() - playedAt) or nil
end
ns.lockouts = function() return lockoutsNow end
ns.talents = function()
  refresh()
  return { plan = plan, remaining = remaining, unspent = unspentNow, level = levelNow, spec = planSpec,
    specName = dualSpec() and SPEC_NAMES[planSpec] or nil, counted = counted }
end
ns.pointRow, ns.fillRow = pointRow, fillRow
ns.setPanel = setShown
ns.setLocked = setLocked
ns.setList = function(show) TuxForgeDB.noList = not show; placeList() end
ns.setMinimap = function(show) TuxForgeDB.minimapHidden = not show; button:SetShown(show) end
