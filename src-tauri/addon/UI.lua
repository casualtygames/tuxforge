-- The TuxForge window: your characters, items, professions, lockouts,
-- session and talent build, with tabs down the side. /tux or the minimap
-- button opens it. Its frames are its own, and it only reads what
-- TuxForge.lua records (that file shares `ns` with this one).

local _, ns = ...
ns = ns or {}

local W, H, SIDE, PAD = 780, 500, 180, 20
local MIN_W, MIN_H, MAX_W, MAX_H = 700, 420, 1400, 1000
local LIST_W = W - SIDE - PAD * 2 - 26 -- beside the scroll bar, until the window is laid out
local FONT = STANDARD_TEXT_FONT or "Fonts\\FRIZQT__.TTF"
local WHITE = "Interface\\Buttons\\WHITE8X8"

-- The app's colours.
local C = {
  bg = { 0.086, 0.09, 0.114, 0.97 },
  side = { 0.11, 0.114, 0.141, 1 },
  card = { 0.133, 0.137, 0.169, 1 },
  hover = { 0.18, 0.188, 0.224, 1 },
  line = { 0.2, 0.208, 0.243, 1 },
  accent = { 1, 0.596, 0.357, 1 },
  text = { 0.949, 0.949, 0.961 },
  muted = { 0.667, 0.682, 0.729 },
  dim = { 0.45, 0.46, 0.5 },
  gold = { 1, 0.82, 0 },
  good = { 0.118, 1, 0 },
  sky = { 0.36, 0.62, 1 },
  bad = { 1, 0.36, 0.36 },
}

local ICONS = "Interface\\AddOns\\TuxForge\\" -- the app writes the window's pictures here
local function db() return TuxForgeDB or {} end
local function try(f, ...)
  if type(f) ~= "function" then return end
  local ok, a, b, c, d = pcall(f, ...)
  if ok then return a, b, c, d end
end

-- Drawing helpers --------------------------------------------------------

local function paint(t, c, a)
  if t.SetColorTexture then
    t:SetColorTexture(c[1], c[2], c[3], a or c[4] or 1)
  else
    t:SetTexture(WHITE)
    t:SetVertexColor(c[1], c[2], c[3], a or c[4] or 1)
  end
  return t
end
local function fill(f, c, layer)
  local t = f:CreateTexture(nil, layer or "BACKGROUND")
  t:SetAllPoints()
  return paint(t, c)
end
-- A one-pixel line around a frame.
local function outline(f, c)
  for _, side in ipairs({ { "TOPLEFT", "TOPRIGHT", nil, 1 }, { "BOTTOMLEFT", "BOTTOMRIGHT", nil, 1 },
      { "TOPLEFT", "BOTTOMLEFT", 1, nil }, { "TOPRIGHT", "BOTTOMRIGHT", 1, nil } }) do
    local t = f:CreateTexture(nil, "BORDER")
    t:SetPoint(side[1])
    t:SetPoint(side[2])
    if side[3] then t:SetWidth(1) else t:SetHeight(1) end
    paint(t, c)
  end
end
local function text(parent, size, c, flags)
  local fs = parent:CreateFontString(nil, "OVERLAY")
  fs:SetFont(FONT, size or 12, flags or "")
  fs:SetTextColor(c[1], c[2], c[3])
  fs:SetJustifyH("LEFT")
  return fs
end
local function hexOf(c)
  return ("%02x%02x%02x"):format(math.floor(c[1] * 255 + 0.5), math.floor(c[2] * 255 + 0.5), math.floor(c[3] * 255 + 0.5))
end
local function paintText(s, c) return "|cff" .. hexOf(c) .. s .. "|r" end

local function number(n)
  n = math.floor((n or 0) + 0.5)
  if BreakUpLargeNumbers then return BreakUpLargeNumbers(n) end
  return tostring(n)
end
-- "19g 66s 9c", leaving out parts that are 0, with the letters in the
-- coins' colours.
local function coin(n)
  n = math.floor(n or 0)
  if n == 0 then return "0" end
  local g, sv, c = math.floor(n / 10000), math.floor(n % 10000 / 100), n % 100
  local parts = {}
  if g > 0 then parts[#parts + 1] = number(g) .. "|cffffd100g|r" end
  if sv > 0 then parts[#parts + 1] = sv .. "|cffc7c7cfs|r" end
  if c > 0 then parts[#parts + 1] = c .. "|cffeda55fc|r" end
  return table.concat(parts, " ")
end
local function signed(n)
  if n == 0 then return "0" end
  return (n < 0 and "-" or "+") .. coin(math.abs(n))
end
local function long(seconds)
  seconds = math.floor(seconds or 0)
  local d, h, m = math.floor(seconds / 86400), math.floor(seconds % 86400 / 3600), math.floor(seconds % 3600 / 60)
  if d > 0 then return ("%dd %dh"):format(d, h) end
  return ("%dh %02dm"):format(h, m)
end
local function duration(s) return ns.duration and ns.duration(s) or long(s) end

local function classOf(c)
  local file = c.classID and GetClassInfo and select(2, try(GetClassInfo, c.classID))
  local col = file and RAID_CLASS_COLORS and RAID_CLASS_COLORS[file]
  return col and { col.r, col.g, col.b } or C.text, file
end
local function classIcon(tex, file)
  local coords = file and CLASS_ICON_TCOORDS and CLASS_ICON_TCOORDS[file]
  if coords then
    tex:SetTexture("Interface\\TargetingFrame\\UI-Classes-Circles")
    tex:SetTexCoord(coords[1], coords[2], coords[3], coords[4])
  else
    tex:SetTexture("Interface\\Icons\\INV_Misc_QuestionMark")
    tex:SetTexCoord(0.07, 0.93, 0.07, 0.93)
  end
end
local function qualityColor(q)
  local c = q and ITEM_QUALITY_COLORS and ITEM_QUALITY_COLORS[q]
  return c and { c.r, c.g, c.b } or C.text
end

-- Every saved character, highest level first. KEY gives each one's
-- "Name-Realm", kept apart so nothing extra is saved with it.
local KEY = setmetatable({}, { __mode = "k" })
local function characters()
  local list = {}
  for key, c in pairs(db().characters or {}) do
    if type(c) == "table" and c.name then
      KEY[c] = key
      list[#list + 1] = c
    end
  end
  table.sort(list, function(a, b)
    if (a.level or 0) ~= (b.level or 0) then return (a.level or 0) > (b.level or 0) end
    return a.name < b.name
  end)
  return list
end
local function me() return (db().characters or {})[ns.key and ns.key() or ""] end
local earlierSessions, byKey -- with the Session tab

-- A canvas: widgets laid out top to bottom in a scrolling area, drawn
-- afresh each time a tab refreshes. Widgets are kept and reused.
local Canvas = {}
Canvas.__index = Canvas
local function canvas(parent, top)
  local sf = CreateFrame("ScrollFrame", nil, parent, "UIPanelScrollFrameTemplate")
  sf:SetPoint("TOPLEFT", 0, -(top or 0))
  sf:SetPoint("BOTTOMRIGHT", -26, 0)
  local child = CreateFrame("Frame", nil, sf)
  child:SetSize(LIST_W, 1)
  sf:SetScrollChild(child)
  return setmetatable({ child = child, scroll = sf, width = LIST_W, y = 0, pools = {} }, Canvas)
end
function Canvas:reset()
  for _, pool in pairs(self.pools) do
    for i = 1, #pool do pool[i]:Hide() end
    pool.used = 0
  end
  self.y = 0
end
function Canvas:get(kind, make)
  local pool = self.pools[kind]
  if not pool then
    pool = { used = 0 }
    self.pools[kind] = pool
  end
  pool.used = pool.used + 1
  local w = pool[pool.used]
  if not w then
    w = make(self.child)
    pool[pool.used] = w
  end
  w:ClearAllPoints()
  w:Show()
  return w
end
-- The scroll bar only shows when there's more than fits.
function Canvas:finish()
  self.child:SetHeight(math.max(1, self.y))
  local need = self.y > (self.scroll:GetHeight() or 0) + 1
  local bar = self.scroll.ScrollBar
  if type(bar) == "table" and bar.SetShown then bar:SetShown(need) end
  if not need then self.scroll:SetVerticalScroll(0) end
end
function Canvas:gap(n) self.y = self.y + (n or 10) end

function Canvas:heading(title, right)
  local h = self:get("heading", function(p)
    local f = CreateFrame("Frame", nil, p)
    f:SetHeight(22)
    f.title = text(f, 13, C.gold)
    f.title:SetPoint("LEFT")
    f.right = text(f, 11, C.muted)
    f.right:SetPoint("RIGHT")
    f.right:SetJustifyH("RIGHT")
    local rule = f:CreateTexture(nil, "ARTWORK")
    rule:SetPoint("BOTTOMLEFT")
    rule:SetPoint("BOTTOMRIGHT")
    rule:SetHeight(1)
    paint(rule, C.line)
    return f
  end)
  h:SetPoint("TOPLEFT", 0, -self.y)
  h:SetWidth(self.width)
  h.title:SetText(title)
  h.right:SetText(right or "")
  self.y = self.y + 28
end

function Canvas:note(s, c, size)
  local n = self:get("note" .. (size or 12), function(p)
    local fs = text(p, size or 12, C.muted)
    fs:SetWordWrap(true)
    return fs
  end)
  n:SetPoint("TOPLEFT", 0, -self.y)
  n:SetWidth(self.width)
  n:SetTextColor((c or C.muted)[1], (c or C.muted)[2], (c or C.muted)[3])
  n:SetText(s)
  self.y = self.y + math.max(14, n:GetStringHeight() or 14) + 6
end

-- A row: an optional icon, then columns of { text, width, justify, colour }.
-- The last column without a width takes the rest. tip(tooltip) fills the
-- tooltip on hover.
local function makeRow(p)
  local r = CreateFrame("Button", nil, p)
  r.bg = r:CreateTexture(nil, "BACKGROUND")
  r.bg:SetAllPoints()
  r.icon = r:CreateTexture(nil, "ARTWORK")
  r.icon:SetPoint("LEFT", 6, 0)
  r.cols = {}
  for i = 1, 6 do
    local fs = text(r, 12, C.text)
    fs:SetWordWrap(false)
    r.cols[i] = fs
  end
  r:SetScript("OnEnter", function(self)
    if self.header then return end
    paint(self.bg, C.hover)
    if self.tip then
      GameTooltip:SetOwner(self, "ANCHOR_RIGHT")
      pcall(self.tip, GameTooltip)
      GameTooltip:Show()
    end
  end)
  r:SetScript("OnLeave", function(self)
    paint(self.bg, C.card, self.stripe and 0.55 or 0)
    GameTooltip:Hide()
  end)
  r:SetScript("OnClick", function(self) if self.click then self.click() end end)
  return r
end
function Canvas:row(spec)
  local r = self:get("row", makeRow)
  local h = spec.height or (spec.header and 20 or 28)
  r:SetPoint("TOPLEFT", 0, -self.y)
  r:SetSize(self.width, h)
  r.header, r.tip, r.click, r.stripe = spec.header, spec.tip, spec.click, spec.stripe
  paint(r.bg, C.card, r.stripe and 0.55 or 0)
  local x = 8
  if spec.icon then
    local size = spec.iconSize or (h - 8)
    r.icon:SetSize(size, size)
    if spec.classFile ~= nil then
      classIcon(r.icon, spec.classFile)
    else
      r.icon:SetTexture(spec.icon)
      r.icon:SetTexCoord(0.07, 0.93, 0.07, 0.93)
    end
    r.icon:SetDesaturated(spec.grey and true or false)
    r.icon:Show()
    x = size + 14
  else
    r.icon:Hide()
  end
  -- Columns before the one without a width go from the left, those after
  -- it from the right, and it takes the room between.
  local cols = spec.cols
  local flex
  for i, col in ipairs(cols) do
    if not col[2] then flex = i; break end
  end
  local lefts, rights = {}, {}
  for i = 1, flex or #cols do
    lefts[i] = x
    if i ~= flex then x = x + cols[i][2] + 8 end
  end
  local right = 8
  for i = #cols, (flex or #cols) + 1, -1 do
    rights[i] = right
    right = right + (cols[i][2] or 0) + 8
  end
  for i, fs in ipairs(r.cols) do
    local col = cols[i]
    if col then
      fs:ClearAllPoints()
      fs:SetFont(FONT, spec.header and 11 or (col.size or 12), "")
      if i == flex then
        fs:SetPoint("LEFT", r, "LEFT", lefts[i], 0)
        fs:SetPoint("RIGHT", r, "RIGHT", -right, 0)
      elseif lefts[i] then
        fs:SetPoint("LEFT", r, "LEFT", lefts[i], 0)
        fs:SetWidth(col[2])
      else
        fs:SetPoint("RIGHT", r, "RIGHT", -rights[i], 0)
        fs:SetWidth(col[2] or 0)
      end
      fs:SetJustifyH(col[3] or "LEFT")
      local c = spec.header and C.dim or col[4] or C.text
      fs:SetTextColor(c[1], c[2], c[3])
      fs:SetText(col[1] or "")
      fs:Show()
    else
      fs:Hide()
    end
  end
  self.y = self.y + h + (spec.header and 2 or 1)
end

-- A progress bar with an optional second part (rested XP) after the fill.
function Canvas:bar(value, max, extra, label, height, c)
  local b = self:get("bar", function(p)
    local f = CreateFrame("Frame", nil, p)
    fill(f, C.line)
    f.extra = f:CreateTexture(nil, "ARTWORK")
    f.extra:SetPoint("TOPLEFT")
    f.extra:SetPoint("BOTTOMLEFT")
    paint(f.extra, C.sky, 0.55)
    f.fill = f:CreateTexture(nil, "ARTWORK", nil, 1)
    f.fill:SetPoint("TOPLEFT")
    f.fill:SetPoint("BOTTOMLEFT")
    f.label = text(f, 11, C.text, "OUTLINE")
    f.label:SetPoint("CENTER")
    return f
  end)
  height = height or 14
  b:SetPoint("TOPLEFT", 0, -self.y)
  b:SetSize(self.width, height)
  local share = (max and max > 0) and math.min(1, (value or 0) / max) or 0
  local more = (max and max > 0 and extra) and math.min(1 - share, extra / max) or 0
  paint(b.fill, c or C.accent)
  b.fill:SetWidth(math.max(0.01, self.width * share))
  b.fill:SetShown(share > 0)
  b.extra:ClearAllPoints()
  b.extra:SetPoint("TOPLEFT", self.width * share, 0)
  b.extra:SetPoint("BOTTOMLEFT", self.width * share, 0)
  b.extra:SetWidth(math.max(0.01, self.width * more))
  b.extra:SetShown(more > 0)
  b.label:SetText(label or "")
  self.y = self.y + height + 8
end

-- Stat tiles side by side: { { label, value, colour }, ... }.
function Canvas:tiles(list)
  local gap = 8
  local w = (self.width - gap * (#list - 1)) / #list
  for i, t in ipairs(list) do
    local tile = self:get("tile", function(p)
      local f = CreateFrame("Frame", nil, p)
      f:SetHeight(54)
      fill(f, C.card)
      outline(f, C.line)
      f.label = text(f, 11, C.muted)
      f.label:SetPoint("TOPLEFT", 10, -9)
      f.label:SetPoint("RIGHT", -8, 0)
      f.label:SetWordWrap(false)
      f.value = text(f, 15, C.text)
      f.value:SetPoint("BOTTOMLEFT", 10, 9)
      f.value:SetPoint("RIGHT", -8, 0)
      f.value:SetWordWrap(false)
      return f
    end)
    tile:SetPoint("TOPLEFT", (i - 1) * (w + gap), -self.y)
    tile:SetWidth(w)
    tile.label:SetText(t[1])
    local c = t[3] or C.text
    tile.value:SetTextColor(c[1], c[2], c[3])
    tile.value:SetText(t[2] or "–")
    -- Smaller text rather than cut off, when the window is narrow.
    local size = 15
    tile.value:SetFont(FONT, size, "")
    local measure = tile.value.GetUnboundedStringWidth or tile.value.GetStringWidth
    while size > 10 and (measure(tile.value) or 0) > w - 18 do
      size = size - 1
      tile.value:SetFont(FONT, size, "")
    end
  end
  self.y = self.y + 54 + 12
end

-- A setting that turns on and off.
function Canvas:toggle(label, detail, on, set)
  local t = self:get("toggle", function(p)
    local f = CreateFrame("Button", nil, p)
    f:SetHeight(40)
    f.bg = fill(f, C.card, "BACKGROUND")
    f.bg:SetAlpha(0)
    f.box = CreateFrame("Frame", nil, f)
    f.box:SetSize(18, 18)
    f.box:SetPoint("LEFT", 8, 0)
    fill(f.box, C.card)
    outline(f.box, C.line)
    f.check = f.box:CreateTexture(nil, "OVERLAY")
    f.check:SetTexture("Interface\\Buttons\\UI-CheckBox-Check")
    f.check:SetPoint("CENTER")
    f.check:SetSize(22, 22)
    f.label = text(f, 13, C.text)
    f.label:SetPoint("TOPLEFT", 36, -5)
    f.detail = text(f, 11, C.muted)
    f.detail:SetPoint("TOPLEFT", f.label, "BOTTOMLEFT", 0, -3)
    f:SetScript("OnEnter", function(self) self.bg:SetAlpha(1) end)
    f:SetScript("OnLeave", function(self) self.bg:SetAlpha(0) end)
    f:SetScript("OnClick", function(self)
      self.on = not self.on
      self.check:SetShown(self.on)
      pcall(self.set, self.on)
      if PlaySound and SOUNDKIT then pcall(PlaySound, self.on and SOUNDKIT.IG_MAINMENU_OPTION_CHECKBOX_ON or SOUNDKIT.IG_MAINMENU_OPTION_CHECKBOX_OFF) end
    end)
    return f
  end)
  t:SetPoint("TOPLEFT", 0, -self.y)
  t:SetWidth(self.width)
  t.on, t.set = on and true or false, set
  t.check:SetShown(t.on)
  t.label:SetText(label)
  t.detail:SetText(detail or "")
  self.y = self.y + 44
end

-- A flat button.
local function button(parent, label, width, onClick)
  local b = CreateFrame("Button", nil, parent)
  b:SetSize(width or 120, 26)
  b.bg = fill(b, C.card)
  outline(b, C.line)
  b.label = text(b, 12, C.text)
  b.label:SetPoint("CENTER")
  b.label:SetText(label)
  b:SetScript("OnEnter", function(self) paint(self.bg, C.hover) end)
  b:SetScript("OnLeave", function(self) paint(self.bg, C.card) end)
  b:SetScript("OnClick", function(self) pcall(onClick, self) end)
  return b
end
function Canvas:buttons(list)
  local x = 0
  for _, spec in ipairs(list) do
    local b = self:get("button", function(p) return button(p, "", 120, function(self) if self.run then self.run() end end) end)
    b:SetPoint("TOPLEFT", x, -self.y)
    b:SetWidth(spec[3] or 150)
    b.label:SetText(spec[1])
    b.run = spec[2]
    x = x + (spec[3] or 150) + 8
  end
  self.y = self.y + 34
end

-- The window -------------------------------------------------------------

local win = CreateFrame("Frame", "TuxForgeWindow", UIParent)
win:Hide()
win:SetSize(W, H)
win:SetFrameStrata("HIGH")
win:SetToplevel(true)
win:SetClampedToScreen(true)
win:SetMovable(true)
win:EnableMouse(true)
win:RegisterForDrag("LeftButton")
fill(win, C.bg)
outline(win, C.line)
win:SetScript("OnDragStart", function(self) self:StartMoving() end)
win:SetScript("OnDragStop", function(self)
  self:StopMovingOrSizing()
  local point, _, relative, x, y = self:GetPoint()
  db().window = { point, relative, x, y }
end)
-- Escape closes it, like the game's own windows.
if type(UISpecialFrames) == "table" then table.insert(UISpecialFrames, "TuxForgeWindow") end

local side = CreateFrame("Frame", nil, win)
side:SetPoint("TOPLEFT", 1, -1)
side:SetPoint("BOTTOMLEFT", 1, 1)
side:SetWidth(SIDE)
fill(side, C.side)
local sideRule = side:CreateTexture(nil, "BORDER")
sideRule:SetPoint("TOPRIGHT")
sideRule:SetPoint("BOTTOMRIGHT")
sideRule:SetWidth(1)
paint(sideRule, C.line)

-- The penguin on the anvil, which the app writes beside this file.
local logo = side:CreateTexture(nil, "ARTWORK")
logo:SetSize(38, 38)
logo:SetPoint("TOPLEFT", 12, -12)
logo:SetTexture(ICONS .. "Logo")
local brand = text(side, 17, C.accent)
brand:SetPoint("TOPLEFT", logo, "TOPRIGHT", 8, -3)
brand:SetText("TuxForge")
local version = text(side, 10, C.dim)
version:SetPoint("TOPLEFT", brand, "BOTTOMLEFT", 0, -2)
do
  local get = (C_AddOns and C_AddOns.GetAddOnMetadata) or GetAddOnMetadata
  local v = get and try(get, "TuxForge", "Version")
  version:SetText(v and ("Version " .. v) or "")
end

local title = text(win, 19, C.text)
title:SetPoint("TOPLEFT", SIDE + PAD, -18)
local subtitle = text(win, 12, C.muted)
subtitle:SetPoint("TOPLEFT", title, "BOTTOMLEFT", 0, -4)
subtitle:SetPoint("RIGHT", win, "RIGHT", -60, 0)
subtitle:SetWordWrap(false)

-- A pulsing red dot after the title while the Session tab shows the
-- session being played now.
local liveDot = CreateFrame("Frame", nil, win)
liveDot:SetSize(18, 18)
liveDot:SetPoint("LEFT", title, "RIGHT", 8, 0)
liveDot:Hide()
local function dot(size, alpha)
  local t = liveDot:CreateTexture(nil, "OVERLAY")
  t:SetSize(size, size)
  t:SetPoint("CENTER")
  paint(t, { 0.95, 0.2, 0.2 }, alpha)
  if t.AddMaskTexture and liveDot.CreateMaskTexture then
    local mask = liveDot:CreateMaskTexture()
    mask:SetTexture("Interface\\CHARACTERFRAME\\TempPortraitAlphaMask", "CLAMPTOBLACKADDITIVE", "CLAMPTOBLACKADDITIVE")
    mask:SetAllPoints(t)
    t:AddMaskTexture(mask)
  end
  return t
end
local halo, core = dot(18, 0.35), dot(9, 1)
local beat = 0
liveDot:SetScript("OnUpdate", function(_, elapsed)
  beat = beat + elapsed
  local wave = (math.sin(beat * 4) + 1) / 2
  core:SetAlpha(0.45 + 0.55 * wave)
  halo:SetAlpha(0.5 * wave)
  halo:SetSize(10 + 8 * wave, 10 + 8 * wave)
end)

local close = CreateFrame("Button", nil, win)
close:SetSize(28, 28)
close:SetPoint("TOPRIGHT", -10, -10)
close.bg = fill(close, C.hover)
close.bg:SetAlpha(0)
close.x = text(close, 16, C.muted)
close.x:SetPoint("CENTER", 0, 1)
close.x:SetText("x")
close:SetScript("OnEnter", function(self) self.bg:SetAlpha(1); self.x:SetTextColor(1, 1, 1) end)
close:SetScript("OnLeave", function(self) self.bg:SetAlpha(0); self.x:SetTextColor(C.muted[1], C.muted[2], C.muted[3]) end)
close:SetScript("OnClick", function() win:Hide() end)

local body = CreateFrame("Frame", nil, win)
body:SetPoint("TOPLEFT", SIDE + PAD, -70)
body:SetPoint("BOTTOMRIGHT", -PAD + 6, PAD)

-- Tabs -------------------------------------------------------------------

local tabs, byName, current = {}, {}, nil

local function tabButton(i, tab)
  local b = CreateFrame("Button", nil, side)
  b:SetSize(SIDE - 16, 34)
  b:SetPoint("TOPLEFT", 8, -64 - (i - 1) * 38)
  b.bg = fill(b, C.hover)
  b.bg:SetAlpha(0)
  b.mark = b:CreateTexture(nil, "ARTWORK")
  b.mark:SetPoint("TOPLEFT")
  b.mark:SetPoint("BOTTOMLEFT")
  b.mark:SetWidth(3)
  paint(b.mark, C.accent)
  b.icon = b:CreateTexture(nil, "ARTWORK")
  b.icon:SetSize(18, 18)
  b.icon:SetPoint("LEFT", 12, 0)
  b.icon:SetTexture(tab.icon)
  b.icon:SetVertexColor(C.muted[1], C.muted[2], C.muted[3])
  b.label = text(b, 13, C.muted)
  b.label:SetPoint("LEFT", b.icon, "RIGHT", 10, 0)
  b.label:SetText(tab.label)
  b:SetScript("OnEnter", function(self) if current ~= tab then self.bg:SetAlpha(0.5) end end)
  b:SetScript("OnLeave", function(self) if current ~= tab then self.bg:SetAlpha(0) end end)
  b:SetScript("OnClick", function() ns.show(tab.name) end)
  return b
end

local function refresh()
  if not current or not win:IsShown() then return end
  title:SetText(current.title or current.label)
  subtitle:SetText("")
  liveDot:Hide()
  if not current.built then
    current.built = true
    current.cv = canvas(current.panel, current.top)
    if current.build then pcall(current.build, current.panel, current) end
  end
  -- As wide as the window makes it.
  local width = current.cv.scroll:GetWidth()
  if type(width) == "number" and width > 200 then
    current.cv.width = width
    current.cv.child:SetWidth(width)
  end
  current.cv:reset()
  local ok, err = pcall(current.draw, current.cv, current)
  if not ok then current.cv:note("Couldn't show this tab: " .. tostring(err), C.bad) end
  current.cv:finish()
end

local function selectTab(tab)
  current = tab
  db().tab = tab.name
  for _, t in ipairs(tabs) do
    local on = t == tab
    t.panel:SetShown(on)
    t.button.bg:SetAlpha(on and 1 or 0)
    t.button.mark:SetShown(on)
    local c = on and C.text or C.muted
    t.button.label:SetTextColor(c[1], c[2], c[3])
    t.button.icon:SetVertexColor(c[1], c[2], c[3])
  end
  refresh()
end

local function addTab(tab)
  tabs[#tabs + 1] = tab
  byName[tab.name] = tab
  tab.panel = CreateFrame("Frame", nil, body)
  tab.panel:SetAllPoints()
  tab.panel:Hide()
  tab.button = tabButton(#tabs, tab)
end

-- Overview ---------------------------------------------------------------

local function xpLine(xp, max, rested)
  local s = ("%s / %s XP · %d%%"):format(number(xp), number(max), math.floor(xp / max * 100))
  if rested and rested > 0 then
    s = s .. (" · %s rested (%d%%)"):format(number(rested), math.floor(rested / max * 100 + 0.5))
  end
  return s
end

addTab({
  name = "overview", label = "Overview", icon = ICONS .. "Tab-overview", live = true,
  draw = function(cv)
    local c = me()
    if not c then
      cv:note("Nothing recorded for this character yet. It appears a few seconds after logging in.")
      return
    end
    local colour = classOf(c)
    title:SetText(paintText(c.name, colour))
    subtitle:SetText(("Level %d %s %s%s"):format(c.level or 0, c.race or "", c.className or "",
      c.guild and ("  ·  <" .. c.guild .. ">") or ""))
    local xp, max = try(UnitXP, "player"), try(UnitXPMax, "player")
    local atMax = c.maxLevel and (UnitLevel("player") or 0) >= c.maxLevel
    if not atMax and type(max) == "number" and max > 0 then
      local rested = try(GetXPExhaustion) or 0
      cv:bar(xp, max, rested, xpLine(xp, max, rested), 16)
      cv:gap(2)
    end
    local played, level
    if ns.played then played, level = ns.played() end
    cv:tiles({
      { "Gold", coin(try(GetMoney) or c.money) },
      { "Played", played and long(played) or "–" },
      { "This level", level and long(level) or "–" },
      { "Item level", c.itemLevel and tostring(c.itemLevel) or "–" },
    })

    local s = ns.session and ns.session()
    if s and s.start then
      local seconds = math.max(1, time() - s.start)
      local net = (s.gained or 0) - (s.spent or 0)
      cv:heading("This session", (try(GetRealZoneText)) or "")
      cv:tiles({
        { "Time", long(seconds) },
        { "XP per hour", number((s.xp or 0) / seconds * 3600) },
        { "Gold", signed(net), net < 0 and C.bad or net > 0 and C.good or nil },
        { "Kills · quests", ("%d · %d"):format(s.kills or 0, #(s.quests or {})) },
      })
    end

    cv:heading("Coming up")
    local shown = false
    local t = ns.talents and ns.talents()
    local nextPoint = t and t.remaining and t.remaining[1]
    if nextPoint then
      shown = true
      local ready = t.level >= nextPoint.level and t.unspent > 0
      cv:row({
        icon = nextPoint.icon, grey = not ready,
        cols = {
          { "Next talent", 110, nil, C.muted },
          { ("%s %d/%d"):format(nextPoint.name, nextPoint.rank, nextPoint.max) },
          { ready and paintText(("%d to spend"):format(t.unspent), C.good) or ("level %d"):format(nextPoint.level), 120, "RIGHT" },
        },
        click = function() ns.show("talents") end,
      })
    end
    local now = time()
    for _, alt in ipairs(characters()) do
      for name, at in pairs(type(alt.cooldowns) == "table" and alt.cooldowns or {}) do
        if type(at) == "number" and at <= now then
          shown = true
          cv:row({ icon = "Interface\\Icons\\Trade_Alchemy", cols = {
            { name, 110, nil, C.muted }, { paintText(alt.name, classOf(alt)) },
            { paintText("ready", C.good), 120, "RIGHT" } }, click = function() ns.show("professions") end })
        end
      end
    end
    local soon
    for _, l in ipairs((ns.lockouts and ns.lockouts()) or c.lockouts or {}) do
      if l.resetAt and l.resetAt > now and (not soon or l.resetAt < soon.resetAt) then soon = l end
    end
    if soon then
      shown = true
      cv:row({ icon = "Interface\\Icons\\INV_Misc_Key_10", cols = {
        { "Lockout", 110, nil, C.muted }, { soon.name },
        { "resets in " .. duration(soon.resetAt - now), 120, "RIGHT" } }, click = function() ns.show("lockouts") end })
    end
    if not shown then cv:note("No talent points, cooldowns or lockouts waiting.") end
  end,
})

-- Characters -------------------------------------------------------------

addTab({
  name = "characters", label = "Characters", icon = ICONS .. "Tab-characters", live = true,
  draw = function(cv)
    local list, total = characters(), 0
    local key, now = ns.key and ns.key(), time()
    cv:row({ header = true, cols = { { "Character" }, { "Level", 40, "RIGHT" }, { "iLvl", 34, "RIGHT" },
      { "Rested", 52, "RIGHT" }, { "Gold", 110, "RIGHT" }, { "Seen", 70, "RIGHT" } } })
    for i, c in ipairs(list) do
      local colour, file = classOf(c)
      local mine = KEY[c] == key
      local rested = mine and (try(GetXPExhaustion) or 0) or (ns.restedNow and ns.restedNow(c, now))
      local restedText = "–"
      if rested and c.xpMax and c.xpMax > 0 and not (c.maxLevel and c.level and c.level >= c.maxLevel) then
        restedText = ("%d%%"):format(math.floor(rested / c.xpMax * 100 + 0.5))
      end
      local money = mine and (try(GetMoney) or c.money) or c.money or 0
      total = total + money
      cv:row({
        icon = true, classFile = file or false, stripe = i % 2 == 0,
        cols = {
          { c.name .. paintText("  " .. (c.realm or ""), C.dim), nil, nil, colour },
          { tostring(c.level or "?"), 40, "RIGHT" },
          { c.itemLevel and tostring(c.itemLevel) or "–", 34, "RIGHT", C.muted },
          { restedText, 52, "RIGHT", C.sky },
          { coin(money), 110, "RIGHT" },
          { mine and paintText("now", C.good) or (c.time and (duration(now - c.time) .. " ago") or "–"), 70, "RIGHT", C.muted },
        },
        tip = function(tip)
          tip:SetText(c.name, colour[1], colour[2], colour[3])
          tip:AddLine(("Level %d %s %s"):format(c.level or 0, c.race or "", c.className or ""), 1, 1, 1)
          if c.guild then tip:AddLine("<" .. c.guild .. ">", 0.6, 0.8, 1) end
          if c.zone then tip:AddLine(c.zone .. (c.subzone and c.subzone ~= "" and (", " .. c.subzone) or ""), 0.7, 0.7, 0.7) end
          if c.played then tip:AddDoubleLine("Played", long(c.played), 0.7, 0.7, 0.7, 1, 1, 1) end
          if c.xp and c.xpMax and c.xpMax > 0 and restedText ~= "–" then
            tip:AddDoubleLine("XP", xpLine(c.xp, c.xpMax), 0.7, 0.7, 0.7, 1, 1, 1)
          end
          for _, p in ipairs(c.professions or {}) do
            tip:AddDoubleLine(p.name, ("%d / %d"):format(p.level or 0, p.max or 0), 0.7, 0.7, 0.7, 1, 1, 1)
          end
        end,
      })
    end
    subtitle:SetText(("%d character%s on this account · %s in all"):format(#list, #list == 1 and "" or "s", coin(total)))
    cv:gap(8)
    cv:note("Rested XP for characters you're not playing counts the rest they've gained since they logged out. Hover a character for more.", C.dim, 11)
  end,
})

-- Items ------------------------------------------------------------------

local PLACES = { { "bags", "bags" }, { "bank", "bank" }, { "equipped", "worn" } }

local function itemIndex()
  local index = {}
  for _, c in ipairs(characters()) do
    for _, place in ipairs(PLACES) do
      for id, item in pairs(type(c[place[1]]) == "table" and c[place[1]] or {}) do
        local e = index[id]
        if not e then
          e = { id = id, n = item.n, q = item.q, i = item.i, total = 0, where = {} }
          index[id] = e
        end
        e.n, e.q, e.i = e.n or item.n, e.q or item.q, e.i or item.i
        e.total = e.total + (item.c or 1)
        local w = e.where[c.name]
        if not w then
          w = { name = c.name, colour = classOf(c) }
          e.where[c.name] = w
          e.where[#e.where + 1] = w
        end
        w[place[2]] = (w[place[2]] or 0) + (item.c or 1)
      end
    end
  end
  return index
end

local function whereText(w)
  local parts = {}
  for _, place in ipairs(PLACES) do
    if w[place[2]] then parts[#parts + 1] = ("%d %s"):format(w[place[2]], place[2]) end
  end
  return table.concat(parts, ", ")
end

local MAX_RESULTS = 80
addTab({
  name = "items", label = "Items", icon = ICONS .. "Tab-items", top = 44,
  build = function(panel, tab)
    local box = CreateFrame("EditBox", "TuxForgeSearch", panel)
    box:SetPoint("TOPLEFT")
    box:SetPoint("TOPRIGHT", -6, 0)
    box:SetHeight(32)
    box:SetAutoFocus(false)
    box:SetFont(FONT, 13, "")
    box:SetTextColor(C.text[1], C.text[2], C.text[3])
    box:SetTextInsets(34, 10, 0, 0)
    box:SetMaxLetters(60)
    fill(box, C.card)
    outline(box, C.line)
    local glass = box:CreateTexture(nil, "ARTWORK")
    glass:SetSize(16, 16)
    glass:SetPoint("LEFT", 10, 0)
    glass:SetTexture("Interface\\Common\\UI-Searchbox-Icon")
    glass:SetVertexColor(C.muted[1], C.muted[2], C.muted[3])
    local hint = text(box, 13, C.dim)
    hint:SetPoint("LEFT", 34, 0)
    hint:SetText("Search items on all your characters")
    box:SetScript("OnTextChanged", function(self)
      hint:SetShown((self:GetText() or "") == "")
      refresh()
    end)
    box:SetScript("OnEscapePressed", function(self) self:ClearFocus() end)
    box:SetScript("OnEnterPressed", function(self) self:ClearFocus() end)
    tab.box = box
  end,
  draw = function(cv, tab)
    local query = tab.box and (tab.box:GetText() or ""):lower():match("^%s*(.-)%s*$") or ""
    local index = itemIndex()
    local count, chars = 0, {}
    for _, e in pairs(index) do
      count = count + 1
      for _, w in ipairs(e.where) do chars[w.name] = true end
    end
    local people = 0
    for _ in pairs(chars) do people = people + 1 end
    subtitle:SetText(("%s different items on %d character%s"):format(number(count), people, people == 1 and "" or "s"))
    if query == "" then
      cv:note("Type part of an item's name to see which characters have it, and how many are in their bags, bank or worn.")
      cv:note("The bank is as it was the last time each character opened it.", C.dim, 11)
      return
    end
    local found = {}
    for _, e in pairs(index) do
      if e.n and e.n:lower():find(query, 1, true) then found[#found + 1] = e end
    end
    table.sort(found, function(a, b)
      if (a.q or 0) ~= (b.q or 0) then return (a.q or 0) > (b.q or 0) end
      return a.n < b.n
    end)
    if not found[1] then
      cv:note(("No item matching \"%s\" on your characters."):format(query))
      return
    end
    cv:row({ header = true, cols = { { "Item", 230 }, { "Count", 50, "RIGHT" }, { "Where" } } })
    for i, e in ipairs(found) do
      if i > MAX_RESULTS then
        cv:note(("%d more. Type more of the name to narrow it down."):format(#found - MAX_RESULTS), C.dim, 11)
        break
      end
      local where = {}
      for _, w in ipairs(e.where) do where[#where + 1] = paintText(w.name, w.colour) end
      cv:row({
        icon = e.i or "Interface\\Icons\\INV_Misc_QuestionMark", stripe = i % 2 == 0,
        cols = { { e.n, 230, nil, qualityColor(e.q) }, { number(e.total), 50, "RIGHT" }, { table.concat(where, ", "), nil, nil, C.muted } },
        tip = function(tip)
          if tip.SetItemByID then tip:SetItemByID(e.id) else tip:SetHyperlink("item:" .. e.id) end
          tip:AddLine(" ")
          for _, w in ipairs(e.where) do
            tip:AddDoubleLine(w.name, whereText(w), w.colour[1], w.colour[2], w.colour[3], 1, 1, 1)
          end
        end,
      })
    end
  end,
})

-- Professions ------------------------------------------------------------

addTab({
  name = "professions", label = "Professions", icon = ICONS .. "Tab-professions", live = true,
  draw = function(cv)
    local list, now = characters(), time()
    local cooldowns = {}
    for _, c in ipairs(list) do
      for name, at in pairs(type(c.cooldowns) == "table" and c.cooldowns or {}) do
        if type(at) == "number" then cooldowns[#cooldowns + 1] = { c = c, name = name, at = at } end
      end
    end
    table.sort(cooldowns, function(a, b) return a.at < b.at end)
    if cooldowns[1] then
      cv:heading("Cooldowns")
      for i, cd in ipairs(cooldowns) do
        local ready = cd.at <= now
        cv:row({
          icon = "Interface\\Icons\\Trade_Alchemy", grey = not ready, stripe = i % 2 == 0,
          cols = { { cd.name, 160 }, { cd.c.name, 160, nil, classOf(cd.c) },
            { ready and paintText("Ready", C.good) or ("in " .. duration(cd.at - now)), nil, "RIGHT", C.muted } },
        })
      end
      cv:gap(12)
    end
    local any = false
    for _, c in ipairs(list) do
      if type(c.professions) == "table" and c.professions[1] then
        any = true
        cv:heading(paintText(c.name, classOf(c)), ("Level %d"):format(c.level or 0))
        for _, p in ipairs(c.professions) do
          cv:row({ cols = { { p.name, 180 }, { ("%d / %d"):format(p.level or 0, p.max or 0), nil, "RIGHT", C.muted } }, height = 20 })
          cv:bar(p.level or 0, (p.max and p.max > 0) and p.max or 1, nil, nil, 6,
            (p.max and p.level and p.level >= p.max) and C.good or C.accent)
        end
        cv:gap(6)
      end
    end
    if not any and not cooldowns[1] then
      cv:note("No professions recorded yet. They appear once each character has logged in with TuxForge.")
    end
    subtitle:SetText("Skill levels and crafting cooldowns on all your characters")
  end,
})

-- Lockouts ---------------------------------------------------------------

addTab({
  name = "lockouts", label = "Lockouts", icon = ICONS .. "Tab-lockouts", live = true,
  draw = function(cv)
    local now, key, any = time(), ns.key and ns.key(), false
    for _, c in ipairs(characters()) do
      local list = (KEY[c] == key and ns.lockouts and ns.lockouts()) or c.lockouts or {}
      local active = {}
      for _, l in ipairs(list) do
        if l.resetAt and l.resetAt > now then active[#active + 1] = l end
      end
      table.sort(active, function(a, b) return a.resetAt < b.resetAt end)
      if active[1] then
        any = true
        cv:heading(paintText(c.name, classOf(c)), ("%d locked"):format(#active))
        for i, l in ipairs(active) do
          local bosses = (l.encounters and l.encounters > 0) and ("%d/%d bosses"):format(l.killed or 0, l.encounters) or ""
          cv:row({
            icon = l.raid and "Interface\\Icons\\INV_Misc_Head_Dragon_01" or "Interface\\Icons\\INV_Misc_Key_10",
            stripe = i % 2 == 0,
            cols = { { l.name, 220 }, { bosses, 110, nil, C.muted },
              { "resets in " .. duration(l.resetAt - now) .. (l.extended and " (extended)" or ""), nil, "RIGHT" } },
          })
        end
        cv:gap(8)
      end
    end
    if not any then
      cv:note("No lockouts. A dungeon or raid lockout shows here after you kill one of its bosses.")
    end
    subtitle:SetText("Saved dungeons and raids on all your characters")
  end,
})

-- Session ----------------------------------------------------------------

local KINDS = {
  quests = "Quests", loot = "Looted", vendor = "Vendor", training = "Training", flights = "Flights",
  auction = "Auction house", mail = "Mail", trade = "Trade", repairs = "Repairs", other = "Other",
}
local function sortedMoney(list)
  local out = {}
  for kind, n in pairs(list or {}) do out[#out + 1] = { KINDS[kind] or kind, n } end
  table.sort(out, function(a, b) return a[2] > b[2] end)
  return out
end

-- Sessions before this one, newest first: those the addon has finished,
-- and the last one of each other character (finished at its next login).
-- A session where nothing happened isn't kept.
local function happened(s)
  return (s.xp or 0) > 0 or (s.gained or 0) > 0 or (s.spent or 0) > 0 or (s.kills or 0) > 0
    or (s.deaths or 0) > 0 or (s.level or 0) > (s.startLevel or s.level or 0)
    or next(s.quests or {}) ~= nil or next(s.loot or {}) ~= nil
end
earlierSessions = function()
  local list, key = {}, ns.key and ns.key()
  for _, s in ipairs(db().sessions or {}) do
    if type(s) == "table" and s.start then list[#list + 1] = s end
  end
  for k, s in pairs(db().sessionNow or {}) do
    if k ~= key and type(s) == "table" and s.start and happened(s) then list[#list + 1] = s end
  end
  table.sort(list, function(a, b) return a.start > b.start end)
  return list
end
byKey = function(key)
  return key and (db().characters or {})[key]
end

addTab({
  name = "session", label = "Session", icon = ICONS .. "Tab-session", live = true, top = 40,
  -- Older and Newer step through earlier sessions; view 0 is this one.
  build = function(panel, tab)
    tab.view = 0
    local function go(step)
      local list = earlierSessions()
      tab.view = math.max(0, math.min(#list, tab.view + step))
      refresh()
    end
    tab.older = button(panel, "‹  Older", 100, function() go(1) end)
    tab.older:SetPoint("TOPLEFT")
    tab.newer = button(panel, "Newer  ›", 100, function() go(-1) end)
    tab.newer:SetPoint("TOPRIGHT", -6, 0)
    tab.where = text(panel, 12, C.muted)
    tab.where:SetPoint("LEFT", tab.older, "RIGHT", 12, 0)
    tab.where:SetPoint("RIGHT", tab.newer, "LEFT", -12, 0)
    tab.where:SetJustifyH("CENTER")
    tab.go = go
  end,
  draw = function(cv, tab)
    local list = earlierSessions()
    tab.view = math.min(tab.view or 0, #list)
    local live = tab.view == 0
    local s = live and ns.session and ns.session() or list[tab.view]
    if tab.older then
      tab.older:SetAlpha(tab.view < #list and 1 or 0.35)
      tab.newer:SetAlpha(live and 0.35 or 1)
      tab.where:SetText(live and "This session" or ("Earlier session %d of %d"):format(tab.view, #list))
    end
    if not (s and s.start) then
      cv:note("No session yet.")
      return
    end
    liveDot:SetShown(live)
    local seconds = math.max(1, (live and time() or s.last or s.start) - s.start)
    local net = (s.gained or 0) - (s.spent or 0)
    if live then
      subtitle:SetText(("Since %s · %s"):format(date("%H:%M", s.start), table.concat(s.zones or {}, ", ")))
    else
      local who = byKey(s.key)
      title:SetText(paintText(s.name or "?", who and classOf(who) or C.text) .. paintText(("  level %d"):format(s.level or 0), C.muted))
      subtitle:SetText(("%s · %s"):format(date("%A %b %d, %H:%M", s.start), table.concat(s.zones or {}, ", ")))
    end
    cv:tiles({
      { "Time", long(seconds) },
      { "XP", number(s.xp) .. paintText(("  %s/h"):format(number((s.xp or 0) / seconds * 3600)), C.muted) },
      { "Gold", signed(net), net < 0 and C.bad or net > 0 and C.good or nil },
    })
    cv:tiles({
      { "Kills", number(s.kills) },
      { "Quests", number(#(s.quests or {})) },
      { "Deaths", number(s.deaths), (s.deaths or 0) > 0 and C.bad or nil },
    })

    local income, expenses = sortedMoney(s.income), sortedMoney(s.expenses)
    if income[1] or expenses[1] then
      cv:heading("Gold", ("earned %s · spent %s"):format(coin(s.gained), coin(s.spent)))
      for _, m in ipairs(income) do cv:row({ cols = { { m[1], 200 }, { paintText("+", C.good) .. coin(m[2]), nil, "RIGHT" } }, height = 22 }) end
      for _, m in ipairs(expenses) do cv:row({ cols = { { m[1], 200 }, { paintText("-", C.bad) .. coin(m[2]), nil, "RIGHT" } }, height = 22 }) end
      cv:gap(8)
    end

    local loot = {}
    for id, e in pairs(s.loot or {}) do loot[#loot + 1] = { id = id, e = e } end
    table.sort(loot, function(a, b)
      if (a.e.q or 0) ~= (b.e.q or 0) then return (a.e.q or 0) > (b.e.q or 0) end
      return (a.e.c or 0) > (b.e.c or 0)
    end)
    if loot[1] then
      cv:heading("Loot", ("%d kinds of item"):format(#loot))
      for i, l in ipairs(loot) do
        if i > 30 then
          cv:note(("and %d more"):format(#loot - 30), C.dim, 11)
          break
        end
        cv:row({
          icon = l.e.i or "Interface\\Icons\\INV_Misc_QuestionMark", height = 24,
          cols = { { l.e.n or ("Item " .. l.id), 300, nil, qualityColor(l.e.q) }, { "x" .. number(l.e.c), nil, "RIGHT", C.muted } },
          tip = function(tip) if tip.SetItemByID then tip:SetItemByID(l.id) else tip:SetHyperlink("item:" .. l.id) end end,
        })
      end
      cv:gap(8)
    end

    if s.runs and s.runs[1] then
      cv:heading("Dungeons and raids")
      for _, r in ipairs(s.runs) do
        local took = (r.out or (live and time()) or s.last or r.enter or 0) - (r.enter or 0)
        cv:row({ icon = "Interface\\Icons\\INV_Misc_Key_10", height = 24, cols = {
          { r.name, 220 }, { ("%d boss%s"):format(#(r.bosses or {}), #(r.bosses or {}) == 1 and "" or "es"), 100, nil, C.muted },
          { (live and not r.out) and paintText("in progress", C.good) or long(took), nil, "RIGHT" } } })
      end
      cv:gap(8)
    end

    if s.deathLog and s.deathLog[1] then
      cv:heading("Deaths")
      for _, d in ipairs(s.deathLog) do
        local place = d.run or d.zone or "?"
        if d.subzone and d.subzone ~= "" and d.subzone ~= place then place = place .. ", " .. d.subzone end
        cv:row({ icon = "Interface\\Icons\\Ability_Rogue_FeignDeath", height = 24, cols = {
          { date("%H:%M", d.time), 50, nil, C.muted }, { place }, { ("level %d"):format(d.level or 0), 80, "RIGHT", C.muted } } })
      end
      cv:gap(8)
    end

    local skills = {}
    for name, now in pairs(s.prof or {}) do
      local was = (s.profStart or {})[name]
      if was and now > was then skills[#skills + 1] = ("%s %d → %d"):format(name, was, now) end
    end
    if skills[1] then
      cv:heading("Professions")
      for _, line in ipairs(skills) do cv:note(line, C.text) end
      cv:gap(4)
    end

    if s.quests and s.quests[1] then
      cv:heading("Quests", ("%d turned in"):format(#s.quests))
      for _, q in ipairs(s.quests) do
        cv:row({ height = 22, cols = { { q.name or "?", 340 },
          { (q.xp and q.xp > 0) and (number(q.xp) .. " XP") or "", nil, "RIGHT", C.muted } } })
      end
    end

    -- On this session's page: the latest earlier ones, to open with a click.
    if live and list[1] then
      cv:gap(8)
      cv:heading("Earlier sessions", ("%d kept"):format(#list))
      for i, e in ipairs(list) do
        if i > 12 then
          cv:note("Older goes further back.", C.dim, 11)
          break
        end
        local who = byKey(e.key)
        local colour, file = C.text, false
        if who then colour, file = classOf(who) end
        local enet = (e.gained or 0) - (e.spent or 0)
        cv:row({
          icon = true, classFile = file or false, stripe = i % 2 == 0,
          cols = {
            { e.name or "?", 110, nil, colour },
            { date("%a %b %d, %H:%M", e.start), nil, nil, C.muted },
            { long(math.max(0, (e.last or e.start) - e.start)), 70, "RIGHT" },
            { number(e.xp) .. " XP", 90, "RIGHT", C.muted },
            { signed(enet), 110, "RIGHT", enet < 0 and C.bad or enet > 0 and C.good or C.muted },
          },
          click = function()
            tab.view = i
            refresh()
          end,
        })
      end
    end
  end,
})

-- Talents ----------------------------------------------------------------

addTab({
  name = "talents", label = "Talents", icon = ICONS .. "Tab-talents",
  draw = function(cv)
    local t = ns.talents and ns.talents()
    if not (t and t.plan) then
      cv:note("No build chosen for this character. Choose one on the Talents page in the TuxForge app, then /reload.")
      return
    end
    title:SetText(t.plan.name)
    local total = #(t.plan.points or {})
    local left = #(t.remaining or {})
    subtitle:SetText(("%s%d of %d points taken · %s"):format(t.specName and (t.specName .. " talents · ") or "",
      total - left, total, t.unspent > 0 and paintText(("%d to spend"):format(t.unspent), C.good) or "none to spend"))
    cv:bar(total - left, math.max(1, total), nil, ("%d%%"):format(math.floor((total - left) / math.max(1, total) * 100)), 10)
    if left == 0 then
      cv:note("Build complete: every point follows the plan.", C.good)
      return
    end
    cv:heading("Still to take", ("%d point%s"):format(left, left == 1 and "" or "s"))
    for i, p in ipairs(t.remaining) do
      local ready = t.level >= p.level and t.unspent >= i
      cv:row({
        icon = p.icon, grey = not ready, height = 32, stripe = i % 2 == 0,
        cols = {
          { ("Level %d"):format(p.level), 70, nil, ready and C.good or C.muted },
          { ("%s %d/%d"):format(p.name, p.rank, p.max), 260 },
          { p.tree, nil, "RIGHT", C.sky },
        },
        tip = function(tip)
          if p.spell and p.spell > 0 and tip.SetSpellByID then tip:SetSpellByID(p.spell) else tip:SetText(p.name) end
          tip:AddLine(" ")
          tip:AddLine(("Planned at level %d, rank %d of %d in %s"):format(p.level, p.rank, p.max, p.tree), 0.55, 0.77, 1, true)
        end,
      })
    end
  end,
})

-- Settings ---------------------------------------------------------------

addTab({
  name = "settings", label = "Settings", icon = ICONS .. "Tab-settings",
  draw = function(cv)
    local d = db()
    subtitle:SetText("Saved for all your characters on this account")
    cv:heading("In game")
    cv:toggle("Minimap button", "Left-click opens this window; right-click turns the talent panel on or off.",
      not d.minimapHidden, function(on) if ns.setMinimap then ns.setMinimap(on) end end)
    cv:toggle("Summary in chat when you log in", "Rested XP, crafting cooldowns that are ready and the next lockout reset.",
      d.loginSummary ~= false, function(on) d.loginSummary = on end)
    cv:heading("Talents")
    cv:toggle("Talent panel", "A small panel with your next talents, shown while you have a point to spend.",
      not d.hidden, function(on) if ns.setPanel then ns.setPanel(on, true) end end)
    cv:toggle("Lock the talent panel", "Stops it being dragged by accident.",
      d.locked, function(on) if ns.setLocked then ns.setLocked(on, true) end end)
    cv:toggle("List beside the talent window", "Every talent still to take, next to the game's talent window.",
      not d.noList, function(on) if ns.setList then ns.setList(on) end end)
    cv:heading("Window")
    cv:note("Drag this window by any empty spot, and resize it from its bottom-right corner. This puts it back to its first size and place:")
    cv:buttons({
      { "Reset this window", function() d.window = nil; d.windowSize = nil; ns.place(); refresh() end, 150 },
    })
    cv:gap(6)
    cv:note("The TuxForge app reads what this addon records when you log out or /reload.", C.dim, 11)
  end,
})

-- Opening and closing ----------------------------------------------------

function ns.place()
  local p = db().window
  win:ClearAllPoints()
  if p then
    win:SetPoint(p[1], UIParent, p[2], p[3], p[4])
  else
    win:SetPoint("CENTER", UIParent, "CENTER", 0, 40)
  end
  local size = db().windowSize
  if type(size) == "table" and size[1] and size[2] then
    win:SetSize(math.max(MIN_W, math.min(MAX_W, size[1])), math.max(MIN_H, math.min(MAX_H, size[2])))
  else
    win:SetSize(W, H)
  end
end

-- Resizing from the bottom-right corner; every tab redraws to fit. The
-- size follows the mouse from where it was pressed, worked out here: the
-- game's own StartSizing made the corner jump away from the mouse.
local grip = CreateFrame("Button", nil, win)
grip:SetSize(16, 16)
grip:SetPoint("BOTTOMRIGHT", -3, 3)
grip:SetFrameLevel(win:GetFrameLevel() + 20)
grip:SetNormalTexture("Interface\\ChatFrame\\UI-ChatIM-SizeGrabber-Up")
grip:SetHighlightTexture("Interface\\ChatFrame\\UI-ChatIM-SizeGrabber-Highlight")
grip:SetPushedTexture("Interface\\ChatFrame\\UI-ChatIM-SizeGrabber-Down")
local function clamp(v, low, high) return math.max(low, math.min(high, v)) end
grip:SetScript("OnMouseDown", function(self, mouse)
  if mouse and mouse ~= "LeftButton" then return end
  -- Pinned by its top-left corner, so only the bottom-right moves.
  local left, top = win:GetLeft(), win:GetTop()
  if not (left and top) then return end
  win:ClearAllPoints()
  win:SetPoint("TOPLEFT", UIParent, "BOTTOMLEFT", left, top)
  local scale = win:GetEffectiveScale()
  local x0, y0 = GetCursorPosition()
  local w0, h0 = win:GetWidth(), win:GetHeight()
  self:SetScript("OnUpdate", function()
    local x, y = GetCursorPosition()
    win:SetSize(clamp(w0 + (x - x0) / scale, MIN_W, MAX_W), clamp(h0 + (y0 - y) / scale, MIN_H, MAX_H))
  end)
end)
grip:SetScript("OnMouseUp", function(self)
  if not self:GetScript("OnUpdate") then return end
  self:SetScript("OnUpdate", nil)
  local point, _, relative, x, y = win:GetPoint()
  db().window = { point, relative, x, y }
  db().windowSize = { math.floor(win:GetWidth() + 0.5), math.floor(win:GetHeight() + 0.5) }
  refresh()
end)
local sizing = false
win:SetScript("OnSizeChanged", function()
  -- Once per frame at most while dragging.
  if sizing or not win:IsShown() then return end
  sizing = true
  C_Timer.After(0, function()
    sizing = false
    refresh()
  end)
end)

-- Shows the window on a tab (the last one used, if none is named).
function ns.show(name)
  local tab = byName[name or ""] or byName[db().tab or ""] or tabs[1]
  if not win:IsShown() then
    ns.place()
    if ns.save then ns.save() end
    win:Show()
  end
  selectTab(tab)
end
function ns.toggle()
  if win:IsShown() then win:Hide() else ns.show() end
end

local ALIASES = {
  overview = "overview", characters = "characters", alts = "characters", chars = "characters",
  items = "items", bags = "items", bank = "items", professions = "professions", cooldowns = "professions",
  lockouts = "lockouts", raids = "lockouts", session = "session", talents = "talents",
  settings = "settings", options = "settings", config = "settings",
}
-- /tux <tab>, or /tux search <item>. False if it's neither.
function ns.open(msg)
  local query = msg:match("^search%s+(.+)$") or msg:match("^find%s+(.+)$")
  if query then
    ns.show("items")
    local box = byName.items.box
    if box then box:SetText(query) end
    return true
  end
  if ALIASES[msg] then
    ns.show(ALIASES[msg])
    return true
  end
  return false
end

win:SetScript("OnShow", function()
  if PlaySound and SOUNDKIT then pcall(PlaySound, SOUNDKIT.IG_CHARACTER_INFO_OPEN) end
end)
win:SetScript("OnHide", function()
  if PlaySound and SOUNDKIT then pcall(PlaySound, SOUNDKIT.IG_CHARACTER_INFO_CLOSE) end
  local box = byName.items and byName.items.box
  if box then box:ClearFocus() end
end)
-- Tabs with countdowns and session numbers redraw every few seconds.
local since = 0
win:SetScript("OnUpdate", function(_, elapsed)
  since = since + elapsed
  if since < 5 then return end
  since = 0
  if current and current.live then refresh() end
end)

ns.tabs = byName
