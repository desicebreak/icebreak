-- The well-behaved plugin the other scenarios start from. `yf_activate`
-- succeeds and does nothing, `yf_event` takes its batch and answers nothing,
-- and `yf_hook` answers `"unchanged"` so a hook chain may include this plugin.
local M = {}

function M.yf_activate(_payload: string) end
function M.yf_deactivate() end
function M.yf_event(_payload: string) end

function M.yf_hook(_payload: string): string
	return '"unchanged"'
end

function M.yf_command(_payload: string) end
function M.yf_decorate(_payload: string) end

return M
