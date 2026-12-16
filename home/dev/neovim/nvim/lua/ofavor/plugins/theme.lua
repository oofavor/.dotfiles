-- tokyonight as the highlight engine, recolored with the live palette written by
-- `theme-switch` (~/.config/theme/nvim.lua), falling back to Nix's palette.lua.
local function load_palette()
  local live = (vim.env.XDG_CONFIG_HOME or (vim.env.HOME .. '/.config')) .. '/theme/nvim.lua'
  local ok, p = pcall(dofile, live)
  if ok and type(p) == 'table' then
    return p
  end
  ok, p = pcall(dofile, vim.fn.stdpath 'data' .. '/palette.lua')
  if ok and type(p) == 'table' then
    return p
  end
  return nil
end

local function apply_theme()
  local p = load_palette()
  ---@diagnostic disable-next-line: missing-fields
  require('tokyonight').setup {
    style = 'night',
    styles = {
      comments = { italic = false }, -- Disable italics in comments
      sidebars = 'dark',
      floats = 'dark',
    },
    on_colors = function(c)
      if not p then
        return
      end
      local accent = p.accent or p.base06
      c.bg = p.base00
      c.bg_dark = p.base01
      c.bg_dark1 = p.base01
      c.bg_float = p.base01
      c.bg_popup = p.base01
      c.bg_sidebar = p.base01
      c.bg_statusline = p.base01
      c.bg_highlight = p.base02
      c.bg_visual = p.base02
      c.bg_search = p.base03
      c.border = p.base02
      c.border_highlight = accent

      c.fg = p.base05
      c.fg_dark = p.base04
      c.fg_float = p.base05
      c.fg_sidebar = p.base04
      c.fg_gutter = p.base03
      c.comment = p.base04
      c.dark3 = p.base03
      c.dark5 = p.base04
      c.terminal_black = p.base03

      c.blue = p.base0D
      c.blue0 = p.base02
      c.blue1 = p.base0C
      c.blue2 = p.base0C
      c.blue5 = p.base0D
      c.blue6 = p.base0C
      c.blue7 = p.base02
      c.cyan = p.base0C
      c.teal = p.base0C
      c.green = p.base0B
      c.green1 = p.base0C
      c.green2 = p.base0C
      c.magenta = p.base0E
      c.magenta2 = p.base08
      c.purple = p.base0E
      c.orange = p.base09
      c.yellow = p.base0A
      c.red = p.base08
      c.red1 = p.base08
    end,
    on_highlights = function(hl, c)
      if not p then
        return
      end
      local accent = p.accent or p.base06
      local secondary = p.secondary or p.base05
      hl.CursorLineNr = { fg = accent, bold = true }
      hl.FloatBorder = { fg = p.base03, bg = c.bg_float }
      hl.WinSeparator = { fg = p.base02 }
      hl.TelescopeBorder = { fg = p.base03, bg = c.bg_float }
      hl.TelescopePromptBorder = { fg = p.base03, bg = c.bg_float }
      hl.TelescopePromptTitle = { fg = p.base00, bg = accent, bold = true }
      hl.TelescopePreviewTitle = { fg = p.base00, bg = secondary, bold = true }
    end,
  }

  vim.cmd.colorscheme 'tokyonight-night'
end

return {
  'folke/tokyonight.nvim',
  priority = 1000, -- Make sure to load this before all the other start plugins.
  config = function()
    apply_theme()

    -- Live reload on `pkill -USR1 -x nvim` from `theme-switch`.
    local uv = vim.uv or vim.loop
    if uv and uv.new_signal then
      local sig = uv.new_signal()
      sig:start('sigusr1', vim.schedule_wrap(function()
        package.loaded['tokyonight.colors'] = nil
        apply_theme()
      end))
    end
  end,
}
