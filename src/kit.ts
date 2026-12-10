// The contract between vendebot and a plugin of its person's: one they added and turned on at botzcore, which lists
// it, fetches its part for the page and keeps what it keeps of them (botzcore: cloud/plugins.ts). Not the one that
// draws vendebot itself (kit.ts). Written the same in each plugin's repository (src/kit.ts there).
//
// A plugin is given what botzcore gives every plugin in every one of its apps (its kit: botzcore, app/src/ui/plugins/
// kit.ts), and under `vendebot`, what only vendebot has: its person's bots, and a way to have them know something.

/** The contract, as this vendebot speaks it. */
export const speaks = 7;

/** What botzcore gives a plugin's part, the same in each of its apps: as much of it as vendebot's plugins use. */
export type BotzcoreKit = {
	/** botzcore's own contract, as it speaks it. */
	speaks: number;
	plugin: { id: string; name: string; version: string };
	/** Something of its own that the plugin keeps of the person, by a name of its choosing (`a-z`, digits, `-`): up to 16,000 letters each. */
	kept: {
		get(name: string): Promise<string | undefined>;
		put(name: string, value: string): Promise<void>;
		drop(name: string): Promise<void>;
	};
	/** Those of the person's machines that answer now: where its own program can be told something. */
	machines(): { id: string; name: string; here: boolean }[];
	/** Hands something to its own program on one of those machines, and gives what it answers. */
	tell(machine: string, said: unknown): Promise<unknown>;
	/** Goes to its own page in vendebot, at that path of its own. */
	open(path?: string): void;
	/** Leaves its page: to vendebot's first. */
	close(): void;
	/** Goes somewhere in botzcore, by its address there. */
	go(href: string): void;
	/** Says that something botzcore keeps for it changed. */
	changed(): void;
};

/** A bot of the person's in vendebot, as a plugin is told of it. `look` is as botzcore keeps it (read with `lookOf` of @botzcore/ui). */
export type Bot = { id: string; name: string; look: string | null };

/** What only vendebot gives a plugin. */
export type Vendebot = {
	speaks: number;
	/** The address of its own page in vendebot at that path, for a link to it. */
	href(path?: string): string;
	bots: {
		/** Tells which there are now, and again each time that changes. What it gives back stops it. */
		watch(heard: (bots: Bot[]) => void): () => void;
		/** What this plugin has that bot know, line by line, as it last said (`teach`). */
		taught(bot: string): string[];
		/**
		 * Has a bot know those lines, in the place of the ones this plugin had it know before: none, and it knows
		 * nothing of this plugin's. They are kept among its rules, each marked as this plugin's, which its person sees
		 * there; the rules they wrote themselves, and what other plugins had it know, are left as they are. Rejects, in
		 * words for the person, where it was not done: all of a bot's rules fit in 20,000 letters.
		 */
		teach(bot: string, lines: string[]): Promise<void>;
	};
	/**
	 * The conversations of the person's bots in vendebot, for a plugin that brings one in from elsewhere: as what a
	 * customer writes on a channel of theirs, said to the bot they chose, whose answer the plugin takes back there.
	 * Their person sees each among that bot's, as any other. Since 4.
	 */
	talks: {
		/**
		 * The conversation of a bot that is called that, begun where there is none yet: what it is known by. Vendebot
		 * keeps it under the plugin's name and that one («WhatsApp · Ana»), which is how it tells whose it is, and shows
		 * it by the channel the plugin says it brings them from (`channel`).
		 */
		begin(bot: string, name: string): Promise<string>;
		/**
		 * Says to a bot, in one of its conversations, what whoever writes on the plugin's channel wrote there, in their
		 * own words, and gives all it answers. Vendebot says it to the bot as a customer's, which is not its person's
		 * word, and shows their person only what the customer wrote. Rejects, in words for the person, where the bot
		 * gave no answer.
		 */
		say(bot: string, session: string, text: string): Promise<string>;
		/**
		 * Says that the bot's last answer in a conversation went out to whoever it was for: as it was, or as its person
		 * left it (`text`). Until then it is on offer to them, who may send it, write something else or drop it. Since 6.
		 */
		sent(bot: string, session: string, text?: string): void;
		/**
		 * Says what is known of whoever a conversation is with, for their person to tell them by: their picture, as the
		 * address of an image that carries it whole (`data:image/…`), and how they are reached there besides their
		 * name (a number, an @). Kept by the browser it is said in, and said again whenever it is known. Since 7.
		 */
		about(bot: string, session: string, who: { photo?: string; handle?: string }): void;
	};
	/**
	 * Hands something to another plugin of the person's and goes to its page, which takes it there (`handed`): as the
	 * catalog is handed the products another found in a shop's page. False, and nothing done, where that plugin is
	 * not on or has no page of its own. Since 2.
	 */
	hand(to: string, what: unknown): boolean;
	/**
	 * Asks for more room, or for no more than any other, where its part of a bot is shown: as one that shows a whole
	 * page there does. Whoever draws vendebot gives it what there is. Since 2.
	 */
	room(wide: boolean): void;
	/** What another plugin handed this one, and which it was: once, for asked again there is nothing. Since 2. */
	handed(): { from: string; what: unknown } | undefined;
	/**
	 * Asks that its part of a bot be shown to the person now, as when that bot began doing something they would want
	 * to see there. Whoever draws vendebot shows it where that bot is on show, and does nothing where it is not. Since 3.
	 */
	show(bot: string): void;
};

/** What a plugin's part is given. */
export type PluginKit = BotzcoreKit & { vendebot: Vendebot };

/**
 * One part of a plugin: given a box that is its own to draw in as it likes, and the kit. `path` is what the address
 * says after its name, for its page; for its part of a bot, which bot. What it gives back undoes what it did.
 */
export type PluginPart = (into: HTMLElement, kit: PluginKit, path: string) => void | (() => void);

/**
 * What a plugin has for vendebot, which its module gives as its default: its own page, at an address of its own
 * (`/<id>/…`), and what it has to say of each bot, shown with that bot.
 */
/**
 * What a plugin does for as long as vendebot is open, with nowhere to draw: as hearing of something on a machine of
 * the person's that they should be shown (`show`). Begun once it is on, and what it gives back ends it. Since 3.
 */
export type PluginWatch = (kit: PluginKit) => void | (() => void);

/**
 * The channel a plugin brings conversations in from (`talks`), as vendebot shows each of them by: what it is called
 * («WhatsApp Web»), and what it looks like, as an SVG, which is shown as an image and so runs nothing. Since 5.
 */
export type PluginChannel = {
	label: string;
	icon: string;
	/**
	 * Sends something on the channel to whoever a conversation is with, by what the plugin called it (`talks.begin`):
	 * what the person writes there themselves, or an answer of the bot's they approved. Rejects, in words for the
	 * person, where it did not go out. With none, vendebot's conversations of it are only read. Since 6.
	 */
	send?(kit: PluginKit, name: string, text: string): Promise<void>;
	/** Told that the person will not send what the bot answered in that conversation: what the plugin keeps of it is its own to forget. Since 6. */
	dismiss?(kit: PluginKit, name: string): void;
};

export type PluginParts = { page?: PluginPart; bot?: PluginPart; watch?: PluginWatch; channel?: PluginChannel };

/** Where a plugin can be drawn. */
export type Place = keyof PluginParts;
