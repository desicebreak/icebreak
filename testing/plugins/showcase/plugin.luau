-- Showcase: exercises audio.play, files.save, voice.state, assets.list, and
-- message decoration through the real helper.
local M = {}

local DECORATION = '{"annotation":{"text":"a line under the message, from the plugin and never part of it","tone":"accent"},"marks":[{"text":"preview","style":"highlight"},{"text":"game","style":"bold"}],"tree":{"rows":[{"cells":[{"kind":"icon","src":"asset:logo.png","text":"logo"},{"kind":"text","text":"A card the plugin drew under this message."}]}]}}'

function M.ib_activate(_payload: string) end
function M.ib_deactivate() end
function M.ib_event(_payload: string) end
function M.ib_hook(_payload: string) end

function M.ib_command(payload: string): string?
	local cmd = ib_json_decode(payload)
	local name = if type(cmd) == "table" then cmd.name else nil
	if name == "showcase-play" then
		return '{"value":'
			.. ib_call('{"method":"audio.play","payload":{"asset":"beep","volume":60}}')
			.. "}"
	elseif name == "showcase-file" then
		return '{"value":'
			.. ib_call(
				'{"method":"files.save","payload":{"name":"showcase.txt","text":"Saved by the Showcase plugin. It chose these words; you chose the folder."}}'
			)
			.. "}"
	elseif name == "showcase-call" then
		return '{"value":' .. ib_call('{"method":"voice.state"}') .. "}"
	elseif name == "showcase-list" then
		return '{"value":' .. ib_call('{"method":"assets.list"}') .. "}"
	end
	return nil
end

function M.ib_decorate(_payload: string): string
	return DECORATION
end

return M
