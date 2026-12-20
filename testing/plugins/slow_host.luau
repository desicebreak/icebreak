-- A plugin whose event handler asks Icebreak for an `http.fetch`, which the
-- parent's network gate answers asynchronously via a later event.
local M = {}

function M.ib_activate(_payload: string) end
function M.ib_deactivate() end

function M.ib_event(_payload: string)
	ib_call('{"method":"http.fetch","payload":{"method":"GET","url":"https://api.example.com/version"}}')
end

function M.ib_hook(_payload: string) end
function M.ib_command(_payload: string) end
function M.ib_decorate(_payload: string) end

return M
