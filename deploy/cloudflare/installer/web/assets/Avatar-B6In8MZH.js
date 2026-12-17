import { t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
// src/components/Avatar.tsx
var import_jsx_runtime = require_jsx_runtime();
/**
* Someone's default profile picture: a figure on a rounded square, in colors
* picked from their user id. The desktop app draws the same picture
* (crates/app/src/theme.rs, `avatar`); keep the two in step.
*/
/** Each a strong and a pale shade: a strong figure on the pale shade, or the other way round. */
var COLORS = [
	["#1f5fbf", "#e4eefc"],
	["#2a86c9", "#e2f1fb"],
	["#12806f", "#dcf2ee"],
	["#2e8540", "#e1f3e5"],
	["#b77a06", "#fbf0d4"],
	["#c75a1c", "#fce9dd"],
	["#c03a32", "#fbe4e2"],
	["#b8366f", "#fae3ee"],
	["#6d45b8", "#ece6fa"],
	["#4f2d6b", "#f0e9f5"],
	["#4a5872", "#e8ecf2"]
];
/** Background and figure colors, the same as the desktop app picks. */
function avatarColors(userId) {
	let hash = 0x811c9dc5;
	for (const byte of new TextEncoder().encode(userId)) hash = Math.imul(hash ^ byte, 16777619) >>> 0;
	const pick = hash % (COLORS.length * 2);
	const [strong, pale] = COLORS[Math.floor(pick / 2)];
	return pick % 2 === 0 ? [pale, strong] : [strong, pale];
}
function Avatar({ id, size = 32 }) {
	const [background, figure] = avatarColors(id);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("svg", {
		"aria-hidden": "true",
		width: size,
		height: size,
		viewBox: "0 0 100 100",
		className: "shrink-0",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("clipPath", {
			id: "yaklet-avatar-tile",
			children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)("rect", {
				width: "100",
				height: "100",
				rx: "26"
			})
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("g", {
			clipPath: "url(#yaklet-avatar-tile)",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("rect", {
					width: "100",
					height: "100",
					fill: background
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("circle", {
					cx: "50",
					cy: "40",
					r: "17",
					fill: figure
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("path", {
					d: "M13 100C13 79 29 66 50 66s37 13 37 34Z",
					fill: figure
				})
			]
		})]
	});
}
export { avatarColors as n, Avatar as t };

//# sourceMappingURL=Avatar-B6In8MZH.js.map