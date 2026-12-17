// \0tanstack-start-manifest:v
var tsrStartManifest = () => ({ routes: {
	__root__: {
		filePath: "src/routes/__root.tsx",
		children: [
			"/",
			"/signin",
			"/w/$workspaceId"
		],
		preloads: ["/assets/index-BpU39fC1.js"],
		scripts: [{ attrs: {
			type: "module",
			async: !0,
			src: "/assets/index-BpU39fC1.js"
		} }]
	},
	"/": {
		filePath: "src/routes/index.tsx",
		children: void 0,
		preloads: ["/assets/routes-CEex4WgG.js", "/assets/Avatar-CPuejMuX.js"]
	},
	"/signin": {
		filePath: "src/routes/signin.tsx",
		children: void 0,
		preloads: ["/assets/signin-DPnLhmqe.js"]
	},
	"/w/$workspaceId": {
		filePath: "src/routes/w.$workspaceId.tsx",
		children: [
			"/w/$workspaceId/integrations",
			"/w/$workspaceId/knowledge",
			"/w/$workspaceId/settings",
			"/w/$workspaceId/support",
			"/w/$workspaceId/workflows",
			"/w/$workspaceId/"
		],
		preloads: ["/assets/w._workspaceId-qj-lcn_m.js"]
	},
	"/w/$workspaceId/integrations": {
		filePath: "src/routes/w.$workspaceId.integrations.tsx",
		children: void 0,
		preloads: ["/assets/w._workspaceId.integrations-_S2GNTUl.js", "/assets/AiCard-8AJWLo2A.js"]
	},
	"/w/$workspaceId/knowledge": {
		filePath: "src/routes/w.$workspaceId.knowledge.tsx",
		children: void 0,
		preloads: [
			"/assets/w._workspaceId.knowledge-BfMBZiro.js",
			"/assets/Documents-zJeALDte.js",
			"/assets/knowledge-DG1ZbYxL.js"
		]
	},
	"/w/$workspaceId/settings": {
		filePath: "src/routes/w.$workspaceId.settings.tsx",
		children: void 0,
		preloads: [
			"/assets/w._workspaceId.settings-0qTNlmVf.js",
			"/assets/AiCard-8AJWLo2A.js",
			"/assets/Avatar-CPuejMuX.js"
		]
	},
	"/w/$workspaceId/support": {
		filePath: "src/routes/w.$workspaceId.support.tsx",
		children: void 0,
		preloads: ["/assets/w._workspaceId.support-L9KQfnpy.js", "/assets/Tickets-DfCPU4K6.js"]
	},
	"/w/$workspaceId/workflows": {
		filePath: "src/routes/w.$workspaceId.workflows.tsx",
		children: void 0,
		preloads: [
			"/assets/w._workspaceId.workflows-dPaMqpxL.js",
			"/assets/workflows-T1FfzoIu.js",
			"/assets/Run-BP0bHk_S.js"
		]
	},
	"/w/$workspaceId/": {
		filePath: "src/routes/w.$workspaceId.index.tsx",
		children: void 0,
		preloads: [
			"/assets/w._workspaceId.index-DpuIxXjN.js",
			"/assets/Avatar-CPuejMuX.js",
			"/assets/workflows-T1FfzoIu.js",
			"/assets/knowledge-DG1ZbYxL.js"
		]
	}
} });
export { tsrStartManifest };
