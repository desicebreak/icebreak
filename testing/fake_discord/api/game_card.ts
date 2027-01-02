// A game's widget on a profile's board: the layout the app published and what
// it keeps of Bob, as Discord shapes them
// (https://docs.discord.food/resources/widgets).
import { applications } from "../guild/presence.ts";

export const ENDFIELD = "1600000000000000200";
applications[ENDFIELD] = { id: ENDFIELD, name: "Starfield Outpost", icon: "0a11" };

const field = (value_type: string, presentation_type: string, value: string) => ({ value_type, presentation_type, value });
const words = (value: string) => field("custom_string", "text", value);
const stat = (kind: string, key: string, label: string) => ({
  fields: { value: field("data", kind, key), label: words(label) },
});

export const widgetConfigs = [{
  application_id: ENDFIELD, config_id: "1", display_name: "Card", status: "published",
  published_at: "2026-10-01T00:00:00+00:00", updated_at: "2026-10-01T00:00:00+00:00",
  resolved_assets: [{ key: "hero", asset_id: "0a55", metadata: { width: 480, height: 340, is_animated: false } }],
  surfaces: {
    widget_top: {
      layout: "widget_top_hero",
      components: {
        title: { fields: { text: field("data", "text", "nick") } },
        subtitle_1: { fields: { label: words("Server"), text: field("data", "text", "server") } },
        hero_image: { fields: { image: field("application_asset", "image", "hero") } },
      },
    },
    widget_bottom: {
      layout: "widget_bottom_stats",
      components: {
        stat_1: stat("number", "level", "Authority Level"),
        stat_2: stat("number", "crew", "Crew"),
        stat_3: stat("number", "glory", "Path of Glory"),
        stat_4: stat("text", "since", "Awakening Day"),
        stat_5: stat("number", "valley", "Valley Regional Development Level"),
        stat_6: stat("duration", "playtime_hours", "Played"),
      },
    },
  },
}];

export const identities = [{
  application_id: ENDFIELD, provider_issued_user_id: "b0b",
  profile: {
    username: "bassbob", metadata: null, connection_visible: true, data_trusted: true,
    data: {
      primary: { playtime_hours: 212.5 },
      dynamic: [
        { name: "nick", value: "Bass Bob", type: 1 },
        { name: "server", value: "Americas / Europe", type: 1 },
        { name: "level", value: 56, type: 2 },
        { name: "crew", value: 1024, type: 2 },
        { name: "glory", value: 55, type: 2 },
        { name: "since", value: "2026-01-22", type: 1 },
        { name: "valley", value: 12, type: 2 },
      ],
    },
  },
}];
