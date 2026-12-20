-- A plugin that prints text during `ib_event`. Because the helper's stdout is
-- the framed JSON pipe to Icebreak, `print` must be intercepted and routed to
-- the plugin log stream so the next frame still reads cleanly.
local M = {}

function M.ib_activate(_payload: string) end
function M.ib_deactivate() end

function M.ib_event(_payload: string)
	print("hello")
end

function M.ib_hook(_payload: string) end
function M.ib_command(_payload: string) end
function M.ib_decorate(_payload: string) end

return M
