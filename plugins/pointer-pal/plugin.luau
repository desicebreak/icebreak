-- Pointer Pal: a cat that chases the pointer over the window on the overlay,
-- sits when it catches it, falls asleep after 10 s of stillness, and jumps on
-- click.
local M = {}

local CELL = 32
local SHOWN = 48.0
local STEP = 7.0
local NEAR = 28.0
local AWAKE_FPS = 12
local ASLEEP_FPS = 2
local SLEEP_AFTER_MS = 10000

local state = {
	x = -SHOWN,
	y = -SHOWN,
	placed = false,
	frame = 0,
	pointer_x = nil :: number?,
	pointer_y = nil :: number?,
	still_since = 0,
	asleep = false,
	jump = 0,
}

local function draw()
	local cell = if state.jump > 0 then 4 elseif state.asleep then 3 else state.frame
	local fps = if state.asleep then ASLEEP_FPS else AWAKE_FPS
	local answer = yf_call(yf_json_encode({
		method = "overlay.set",
		payload = {
			sprites = {
				{
					id = "cat",
					image = "cat",
					x = state.x,
					y = state.y,
					width = SHOWN,
					height = SHOWN,
					crop = { cell * CELL, 0, CELL, CELL },
					clickable = true,
				},
			},
			fps = fps,
		},
	}))
	local parsed = yf_json_decode(answer)
	if type(parsed) == "table" and parsed.error ~= nil then
		yf_post(yf_json_encode({
			method = "log",
			payload = { level = "error", message = `the cat couldn't be drawn: {parsed.error}` },
		}))
	end
end

local function step(at_ms: number, px: number?, py: number?, width: number, height: number)
	if not state.placed then
		state.x = width / 2.0
		state.y = height / 2.0
		state.placed = true
		state.still_since = at_ms
	end
	if px ~= state.pointer_x or py ~= state.pointer_y then
		state.pointer_x = px
		state.pointer_y = py
		state.still_since = at_ms
		state.asleep = false
	end
	if state.jump > 0 then
		state.jump -= 1
	end
	if px == nil or py == nil then
		state.frame = 0
		return
	end
	local tx = px - SHOWN / 2.0
	local ty = py + 8.0
	local dx = tx - state.x
	local dy = ty - state.y
	local distance = math.sqrt(dx * dx + dy * dy)
	if distance > NEAR then
		state.x += dx / distance * STEP
		state.y += dy / distance * STEP
		state.frame = if state.frame == 1 then 2 else 1
	else
		state.frame = 0
		if at_ms - state.still_since > SLEEP_AFTER_MS then
			state.asleep = true
		end
	end
end

function M.yf_activate(_payload: string)
	state.x = -SHOWN
	state.y = -SHOWN
	draw()
end

function M.yf_deactivate() end

function M.yf_input(payload: string)
	local input = yf_json_decode(payload)
	if type(input) ~= "table" then
		return
	end
	if input.kind == "overlay_frame" then
		local ptr = input.pointer
		local px = if type(ptr) == "table" then ptr[1] else nil
		local py = if type(ptr) == "table" then ptr[2] else nil
		step(input.at_ms or 0, px, py, input.width or 0, input.height or 0)
	elseif input.kind == "overlay_click" then
		state.jump = 4
		state.asleep = false
	else
		return
	end
	draw()
end

return M
