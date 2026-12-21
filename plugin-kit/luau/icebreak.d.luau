-- Type definitions for Icebreak Luau plugins (API v1).
-- Point luau-lsp at this file for editor completion and static checking.

declare function ib_call(request_json: string): string
declare function ib_post(request_json: string): ()
declare function ib_json_decode(text: string): any
declare function ib_json_encode(value: any): string

export type ActivateAnswer = boolean | string | { error: string? } | nil

export type PluginModule = {
	ib_activate: ((context_json: string) -> ActivateAnswer)?,
	ib_deactivate: ((context_json: string) -> string?)?,
	ib_event: ((batch_json: string) -> ())?,
	ib_hook: ((hook_json: string) -> string?)?,
	ib_command: ((command_json: string) -> string?)?,
	ib_input: ((input_json: string) -> string?)?,
	ib_decorate: ((message_json: string) -> string?)?,
	ib_member_decorate: ((member_json: string) -> string?)?,
	ib_identity: ((identity_json: string) -> string?)?,
	ib_code_block: ((block_json: string) -> string?)?,
}
