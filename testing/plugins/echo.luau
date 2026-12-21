-- The well-behaved plugin the other scenarios start from. `ib_activate`
-- succeeds and does nothing, `ib_event` takes its batch and answers nothing,
-- and `ib_hook` answers `"unchanged"` so a hook chain may include this plugin.
local M = {}

function M.ib_activate(_payload: string) end
function M.ib_deactivate() end
function M.ib_event(_payload: string) end

function M.ib_hook(_payload: string): string
	return '"unchanged"'
end

function M.ib_command(_payload: string) end
function M.ib_decorate(_payload: string) end

return M
