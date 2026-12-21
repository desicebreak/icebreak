-- A plugin that answers nonsense where the ABI says a HookOutcome goes: it
-- returns its own question, and a HookRequest is not a HookOutcome. The helper
-- counts that as a FaultKind::BadAnswer and fails open, so the message goes out
-- as it was and the rest of the chain still runs.
local M = {}

function M.ib_activate(_payload: string) end
function M.ib_deactivate() end
function M.ib_event(_payload: string) end

function M.ib_hook(payload: string): string
	return payload
end

function M.ib_command(_payload: string) end
function M.ib_decorate(_payload: string) end

return M
