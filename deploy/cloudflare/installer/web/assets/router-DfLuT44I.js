import { C as notFound, _ as removeTrailingSlash, a as dummyMatchContext, b as invariant, c as _getAssetMatches, g as cleanPath, m as createNonReactiveReadonlyStore, n as useRouter, o as matchContext, p as createNonReactiveMutableStore, u as RouterCore, v as trimPathLeft, x as rootRouteId, y as trimPathRight } from "./useSelector-mKQTJP4N.js";
import { a as __toESM, i as __exportAll, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { n as UNREACHABLE, t as SOMETHING_WRONG } from "./messages-BH9_xdOK.js";
import { n as useHydrated } from "./ClientOnly-DLTv88na.js";
import { a as getScriptPreloadAttrs, c as resolveManifestCssLink, i as getAssetCrossOrigin, t as appendUniqueUserTags } from "./manifest-DqI8M8_n.js";
import { a as deepEqual, c as functionalUpdate, f as isDangerousProtocol, l as getUrlScheme, p as isModuleNotFoundError, s as escapeHtml } from "./utils-Bi2tW-6M.js";
import { r as redirect } from "./redirect-DFQ6Iwka.js";
import { t as getServerFnById } from "./__23tanstack-start-server-fn-resolver-CWDRBsJO.js";
import { f as TSS_SERVER_FUNCTION, t as createServerFn } from "./createServerFn-DSfcgIZP.js";
import { t as reactUse } from "./utils-Nz2y7nY2.js";
// node_modules/@tanstack/router-core/dist/esm/ssr/bodyScripts.js
function getSsrBodyScriptParts(matches, manifest, nonce, routeScriptAttrs) {
	const assetMatches = _getAssetMatches(matches);
	const routeScripts = [];
	const manifestScripts = [];
	for (const match of assetMatches) for (const script of Array.isArray(match.scripts) ? match.scripts : []) {
		if (!script) continue;
		const { children, ...attrs } = script;
		routeScripts.push({
			tag: "script",
			attrs: {
				...attrs,
				...routeScriptAttrs,
				nonce
			},
			children
		});
	}
	if (manifest) for (const match of assetMatches) for (const asset of manifest.routes[match.routeId]?.scripts ?? []) manifestScripts.push({
		tag: "script",
		attrs: {
			...asset.attrs,
			nonce
		},
		children: asset.children
	});
	return [routeScripts, manifestScripts];
}
function composeSsrBodyScripts([routeScripts, manifestScripts], initialHydrationScripts) {
	if (!initialHydrationScripts) return [...routeScripts, ...manifestScripts];
	return [
		...initialHydrationScripts.before,
		...routeScripts,
		...manifestScripts,
		initialHydrationScripts.boundary
	];
}
// node_modules/@tanstack/router-core/dist/esm/route.js
var BaseRoute = class {
	get to() {
		return this._to;
	}
	get id() {
		return this._id;
	}
	get path() {
		return this._path;
	}
	get fullPath() {
		return this._fullPath;
	}
	constructor(options) {
		this.init = (originalIndex) => {
			this.originalIndex = originalIndex;
			this._branch = void 0;
			const options = this.options;
			const isRoot = !options?.path && !options?.id;
			this.parentRoute = this.options.getParentRoute?.();
			if (isRoot) this._path = rootRouteId;
			else if (!this.parentRoute) invariant();
			let path = isRoot ? rootRouteId : options?.path;
			if (path && path !== "/") path = trimPathLeft(path);
			const customId = options?.id || path;
			const id = isRoot ? rootRouteId : cleanPath((this.parentRoute.id === "__root__" ? "" : this.parentRoute.id) + "/" + (customId ?? ""));
			if (path === "__root__") path = "/";
			const fullPath = id === "__root__" ? "/" : path === void 0 ? this.parentRoute.fullPath : cleanPath(this.parentRoute.fullPath + "/" + path);
			this._path = path;
			this._id = id;
			this._fullPath = fullPath;
			this._to = trimPathRight(fullPath);
		};
		this.addChildren = (children) => {
			return this._addFileChildren(children);
		};
		this._addFileChildren = (children) => {
			if (Array.isArray(children)) this.children = children;
			if (typeof children === "object" && children !== null) this.children = Object.values(children);
			return this;
		};
		this._addFileTypes = () => {
			return this;
		};
		this.updateLoader = (options) => {
			Object.assign(this.options, options);
			return this;
		};
		this.update = (options) => {
			Object.assign(this.options, options);
			return this;
		};
		this.lazy = (lazyFn) => {
			this.lazyFn = lazyFn;
			return this;
		};
		this.redirect = (opts) => redirect({
			from: this.fullPath,
			...opts
		});
		this.options = options || {};
		this.isRoot = !options?.getParentRoute;
		if (options?.id && options?.path) throw new Error(`Route cannot have both an 'id' and a 'path' option.`);
	}
};
var BaseRootRoute = class extends BaseRoute {
	constructor(options) {
		super(options);
	}
};
// node_modules/@tanstack/store/dist/alien.js
/* @__NO_SIDE_EFFECTS__ */
function createReactiveSystem({ update, notify, unwatched }) {
	return {
		link,
		unlink,
		propagate,
		checkDirty,
		shallowPropagate
	};
	function link(dep, sub, version) {
		const prevDep = sub.depsTail;
		if (prevDep !== void 0 && prevDep.dep === dep) return;
		const nextDep = prevDep !== void 0 ? prevDep.nextDep : sub.deps;
		if (nextDep !== void 0 && nextDep.dep === dep) {
			nextDep.version = version;
			sub.depsTail = nextDep;
			return;
		}
		const prevSub = dep.subsTail;
		if (prevSub !== void 0 && prevSub.version === version && prevSub.sub === sub) return;
		const newLink = sub.depsTail = dep.subsTail = {
			version,
			dep,
			sub,
			prevDep,
			nextDep,
			prevSub,
			nextSub: void 0
		};
		if (nextDep !== void 0) nextDep.prevDep = newLink;
		if (prevDep !== void 0) prevDep.nextDep = newLink;
		else sub.deps = newLink;
		if (prevSub !== void 0) prevSub.nextSub = newLink;
		else dep.subs = newLink;
	}
	function unlink(link, sub = link.sub) {
		const dep = link.dep;
		const prevDep = link.prevDep;
		const nextDep = link.nextDep;
		const nextSub = link.nextSub;
		const prevSub = link.prevSub;
		if (nextDep !== void 0) nextDep.prevDep = prevDep;
		else sub.depsTail = prevDep;
		if (prevDep !== void 0) prevDep.nextDep = nextDep;
		else sub.deps = nextDep;
		if (nextSub !== void 0) nextSub.prevSub = prevSub;
		else dep.subsTail = prevSub;
		if (prevSub !== void 0) prevSub.nextSub = nextSub;
		else if ((dep.subs = nextSub) === void 0) unwatched(dep);
		return nextDep;
	}
	function propagate(link) {
		let next = link.nextSub;
		let stack;
		top: do {
			const sub = link.sub;
			let flags = sub.flags;
			if (!(flags & 60)) sub.flags = flags | 32;
			else if (!(flags & 12)) flags = 0;
			else if (!(flags & 4)) sub.flags = flags & -9 | 32;
			else if (!(flags & 48) && isValidLink(link, sub)) {
				sub.flags = flags | 40;
				flags &= 1;
			} else flags = 0;
			if (flags & 2) notify(sub);
			if (flags & 1) {
				const subSubs = sub.subs;
				if (subSubs !== void 0) {
					const nextSub = (link = subSubs).nextSub;
					if (nextSub !== void 0) {
						stack = {
							value: next,
							prev: stack
						};
						next = nextSub;
					}
					continue;
				}
			}
			if ((link = next) !== void 0) {
				next = link.nextSub;
				continue;
			}
			while (stack !== void 0) {
				link = stack.value;
				stack = stack.prev;
				if (link !== void 0) {
					next = link.nextSub;
					continue top;
				}
			}
			break;
		} while (true);
	}
	function checkDirty(link, sub) {
		let stack;
		let checkDepth = 0;
		let dirty = false;
		top: do {
			const dep = link.dep;
			const flags = dep.flags;
			if (sub.flags & 16) dirty = true;
			else if ((flags & 17) === 17) {
				if (update(dep)) {
					const subs = dep.subs;
					if (subs.nextSub !== void 0) shallowPropagate(subs);
					dirty = true;
				}
			} else if ((flags & 33) === 33) {
				if (link.nextSub !== void 0 || link.prevSub !== void 0) stack = {
					value: link,
					prev: stack
				};
				link = dep.deps;
				sub = dep;
				++checkDepth;
				continue;
			}
			if (!dirty) {
				const nextDep = link.nextDep;
				if (nextDep !== void 0) {
					link = nextDep;
					continue;
				}
			}
			while (checkDepth--) {
				const firstSub = sub.subs;
				const hasMultipleSubs = firstSub.nextSub !== void 0;
				if (hasMultipleSubs) {
					link = stack.value;
					stack = stack.prev;
				} else link = firstSub;
				if (dirty) {
					if (update(sub)) {
						if (hasMultipleSubs) shallowPropagate(firstSub);
						sub = link.sub;
						continue;
					}
					dirty = false;
				} else sub.flags &= -33;
				sub = link.sub;
				const nextDep = link.nextDep;
				if (nextDep !== void 0) {
					link = nextDep;
					continue top;
				}
			}
			return dirty;
		} while (true);
	}
	function shallowPropagate(link) {
		do {
			const sub = link.sub;
			const flags = sub.flags;
			if ((flags & 48) === 32) {
				sub.flags = flags | 16;
				if ((flags & 6) === 2) notify(sub);
			}
		} while ((link = link.nextSub) !== void 0);
	}
	function isValidLink(checkLink, sub) {
		let link = sub.depsTail;
		while (link !== void 0) {
			if (link === checkLink) return true;
			link = link.prevDep;
		}
		return false;
	}
}
var queuedEffects = [];
var { link, unlink, propagate, checkDirty, shallowPropagate } = /* @__PURE__ */ createReactiveSystem({
	update(atom) {
		return atom._update();
	},
	notify(effect) {
		queuedEffects[queuedEffectsLength++] = effect;
		effect.flags &= -3;
	},
	unwatched(atom) {
		if (atom.depsTail !== void 0) {
			atom.depsTail = void 0;
			atom.flags = 17;
			purgeDeps(atom);
		}
	}
});
var queuedEffectsLength = 0;
function purgeDeps(sub) {
	const depsTail = sub.depsTail;
	let dep = depsTail !== void 0 ? depsTail.nextDep : sub.deps;
	while (dep !== void 0) dep = unlink(dep, sub);
}
// node_modules/@tanstack/react-router/dist/esm/useMatch.js
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
/**
* Read and select the nearest or targeted route match.
* @link https://tanstack.com/router/latest/docs/framework/react/api/router/useMatchHook
*/
function useMatch(opts) {
	const router = useRouter();
	const nearestRouteId = import_react.useContext(opts.from ? dummyMatchContext : matchContext);
	const routeId = opts.from ?? nearestRouteId;
	const matchStore = router.stores.getMatchStore(routeId);
	{
		const match = matchStore.get();
		if (!match) {
			if (opts.shouldThrow ?? true) invariant();
			return;
		}
		return opts.select ? opts.select(match) : match;
	}
}
// node_modules/@tanstack/react-router/dist/esm/useLoaderData.js
/**
* Read and select the current route's loader data with type‑safety.
*
* Options:
* - `from`/`strict`: Choose which route's data to read and strictness
* - `select`: Map the loader data to a derived value
* - `structuralSharing`: Enable structural sharing for stable references
*
* @returns The loader data (or selected value) for the matched route.
* @link https://tanstack.com/router/latest/docs/framework/react/api/router/useLoaderDataHook
*/
function useLoaderData(opts) {
	return useMatch({
		from: opts.from,
		strict: opts.strict,
		structuralSharing: opts.structuralSharing,
		select: (match) => {
			return opts.select ? opts.select(match.loaderData) : match.loaderData;
		}
	});
}
// node_modules/@tanstack/react-router/dist/esm/useLoaderDeps.js
/**
* Read and select the current route's loader dependencies object.
*
* Options:
* - `from`: Choose which route's loader deps to read
* - `select`: Map the deps to a derived value
* - `structuralSharing`: Enable structural sharing for stable references
*
* @returns The loader deps (or selected value) for the matched route.
* @link https://tanstack.com/router/latest/docs/framework/react/api/router/useLoaderDepsHook
*/
function useLoaderDeps(opts) {
	const { select, ...rest } = opts;
	return useMatch({
		...rest,
		select: (match) => {
			return select ? select(match.loaderDeps) : match.loaderDeps;
		}
	});
}
// node_modules/@tanstack/react-router/dist/esm/useParams.js
/**
* Access the current route's path parameters with type-safety.
*
* Options:
* - `from`/`strict`: Specify the matched route and whether to enforce strict typing
* - `select`: Project the params object to a derived value for memoized renders
* - `structuralSharing`: Enable structural sharing for stable references
* - `shouldThrow`: Throw if the route is not found in strict contexts
*
* @returns The params object (or selected value) for the matched route.
* @link https://tanstack.com/router/latest/docs/framework/react/api/router/useParamsHook
*/
function useParams(opts) {
	return useMatch({
		from: opts.from,
		shouldThrow: opts.shouldThrow,
		structuralSharing: opts.structuralSharing,
		strict: opts.strict,
		select: (match) => {
			const params = opts.strict === false ? match.params : match._strictParams;
			return opts.select ? opts.select(params) : params;
		}
	});
}
// node_modules/@tanstack/react-router/dist/esm/useSearch.js
/**
* Read and select the current route's search parameters with type-safety.
*
* Options:
* - `from`/`strict`: Control which route's search is read and how strictly it's typed
* - `select`: Map the search object to a derived value for render optimization
* - `structuralSharing`: Enable structural sharing for stable references
* - `shouldThrow`: Throw when the route is not found (strict contexts)
*
* @returns The search object (or selected value) for the matched route.
* @link https://tanstack.com/router/latest/docs/framework/react/api/router/useSearchHook
*/
function useSearch(opts) {
	return useMatch({
		from: opts.from,
		strict: opts.strict,
		shouldThrow: opts.shouldThrow,
		structuralSharing: opts.structuralSharing,
		select: (match) => {
			return opts.select ? opts.select(match.search) : match.search;
		}
	});
}
// node_modules/@tanstack/react-router/dist/esm/useNavigate.js
/**
* Imperative navigation hook.
*
* Returns a stable `navigate(options)` function to change the current location
* programmatically. Prefer the `Link` component for user-initiated navigation,
* and use this hook from effects, callbacks, or handlers where imperative
* navigation is required.
*
* Options:
* - `from`: Optional route base used to resolve relative `to` paths.
*
* @returns A function that accepts `NavigateOptions`.
* @link https://tanstack.com/router/latest/docs/framework/react/api/router/useNavigateHook
*/
function useNavigate(_defaultOpts) {
	const router = useRouter();
	return import_react.useCallback((options) => {
		return router.navigate({
			...options,
			from: options.from ?? _defaultOpts?.from
		});
	}, [_defaultOpts?.from, router]);
}
// node_modules/@tanstack/react-router/dist/esm/useRouteContext.js
/**
* Read and select the current route's context with type-safety.
*
* Options:
* - `from`/`strict`: Choose which route's context to read and strictness
* - `select`: Map the route context to a derived value
* - `structuralSharing`: Enable structural sharing for stable references
*
* @returns The route context (or selected value) for the matched route.
* @link https://tanstack.com/router/latest/docs/framework/react/api/router/useRouteContextHook
*/
function useRouteContext(opts) {
	return useMatch({
		...opts,
		select: (match) => opts.select ? opts.select(match.context) : match.context
	});
}
// node_modules/@tanstack/react-router/dist/esm/link.js
var import_jsx_runtime = require_jsx_runtime();
function resolveExternalLink(to, protocolAllowlist) {
	const scheme = typeof to === "string" && getUrlScheme(to);
	if (!scheme) return;
	if (!protocolAllowlist.has(scheme)) return null;
	return to;
}
function resolveIsActive(location, next, activeOptions, basepath) {
	const currentPath = removeTrailingSlash(location.pathname, basepath);
	const nextPath = removeTrailingSlash(next.pathname, basepath);
	if (activeOptions?.exact ? currentPath !== nextPath : !(currentPath.startsWith(nextPath) && (currentPath.length === nextPath.length || currentPath[nextPath.length] === "/"))) return false;
	if (activeOptions?.includeSearch ?? true) {
		if (!deepEqual(location.search, next.search, !activeOptions?.exact, activeOptions?.explicitUndefined)) return false;
	}
	return !activeOptions?.includeHash || location.hash === next.hash;
}
function useLinkProps(options, forwardedRef, host) {
	return getServerLinkProps(useRouter(), options, forwardedRef, host);
}
var STATIC_EMPTY_OBJECT = {};
var STATIC_ACTIVE_OBJECT = { className: "active" };
var ROUTER_OPTION_KEYS = /* @__PURE__ */ new Set([
	"to",
	"params",
	"search",
	"hash",
	"state",
	"mask",
	"from",
	"unsafeRelative",
	"reloadDocument",
	"preload",
	"preloadDelay",
	"hashScrollIntoView",
	"replace",
	"startTransition",
	"resetScroll",
	"viewTransition",
	"ignoreBlocker",
	"activeProps",
	"inactiveProps",
	"activeOptions",
	"_asChild"
]);
function collectElementProps(options, host) {
	const props = {};
	for (const key in options) {
		if (ROUTER_OPTION_KEYS.has(key) || key === "type" && host !== void 0 || key === "disabled" && host === "a") continue;
		props[key] = options[key];
	}
	return props;
}
function applyLinkState(props, options, isActive, href, linkDisabled, host) {
	const { activeProps, inactiveProps, className, style, target } = options;
	const stateProps = functionalUpdate(isActive ? activeProps : inactiveProps, {}) ?? (isActive ? STATIC_ACTIVE_OBJECT : STATIC_EMPTY_OBJECT);
	Object.assign(props, stateProps);
	props.href = href;
	if (host !== "a") props.disabled = linkDisabled;
	props.target = target;
	const stateStyle = stateProps.style;
	if (style || stateStyle) props.style = style && stateStyle ? {
		...style,
		...stateStyle
	} : style || stateStyle;
	const stateClassName = stateProps.className;
	if (className || stateClassName) props.className = className ? stateClassName ? `${className} ${stateClassName}` : className : stateClassName;
	if (linkDisabled) {
		props.role = "link";
		props["aria-disabled"] = true;
	}
	if (isActive) {
		props["data-status"] = "active";
		props["aria-current"] = "page";
	}
	return props;
}
function getServerLinkProps(router, options, forwardedRef, host) {
	const { to, disabled, activeOptions } = options;
	const directExternalLink = resolveExternalLink(to, router.protocolAllowlist);
	const next = directExternalLink === void 0 ? router.buildLocation(options) : void 0;
	const hrefOption = next ? getHrefOption(next, router, disabled) : directExternalLink ?? void 0;
	const linkDisabled = disabled || !hrefOption;
	const externalLink = directExternalLink ?? (hrefOption && getUrlScheme(hrefOption) ? hrefOption : void 0);
	const props = collectElementProps(options, host);
	props.ref = forwardedRef;
	if (externalLink) {
		props.href = externalLink;
		return props;
	}
	return applyLinkState(props, options, !!next && !(!disabled && !hrefOption) && !activeOptions?.includeHash && resolveIsActive(router.stores.location.get(), next, activeOptions, router.basepath), hrefOption, linkDisabled, host);
}
function getHrefOption(next, router, disabled) {
	if (disabled) return;
	const location = next.maskedLocation ?? next;
	const href = location.external ? location.publicHref : router.history.createHref(location.publicHref) || "/";
	if ((location.external || href !== location.publicHref) && isDangerousProtocol(href, router.protocolAllowlist)) return;
	return href;
}
/**
* A strongly-typed anchor component for declarative navigation.
* Handles path, search, hash and state updates with optional route preloading
* and active-state styling.
*
* Props:
* - `preload`: Controls route preloading (eg. 'intent', 'render', 'viewport', true/false)
* - `preloadDelay`: Delay in ms before preloading on focus, hover, or viewport entry
* - `activeProps`/`inactiveProps`: Additional props merged when link is active/inactive
* - `resetScroll`/`hashScrollIntoView`: Control scroll behavior on navigation
* - `viewTransition`/`startTransition`: Use View Transitions/React transitions for navigation
* - `ignoreBlocker`: Bypass registered blockers
*
* @returns An anchor-like element that navigates without full page reloads.
* @link https://tanstack.com/router/latest/docs/framework/react/api/router/linkComponent
*/
var Link = import_react.memo(import_react.forwardRef((props, ref) => {
	const host = props._asChild || "a";
	const linkProps = useLinkProps(props, ref, host);
	const children = typeof props.children === "function" ? props.children({ isActive: linkProps["data-status"] === "active" }) : props.children;
	return import_react.createElement(host, linkProps, children);
}), areLinkPropsEqual);
function areLinkPropsEqual(prev, next) {
	let extraKeys = 0;
	for (const key in next) {
		extraKeys++;
		if (prev[key] === next[key]) continue;
		if (!ROUTER_OPTION_KEYS.has(key) || !deepEqual(prev[key], next[key], false, true)) return false;
	}
	for (const _key in prev) extraKeys--;
	return extraKeys === 0;
}
// node_modules/@tanstack/react-router/dist/esm/route.js
var Route$10 = class extends BaseRoute {
	/**
	* @deprecated Use the `createRoute` function instead.
	*/
	constructor(options) {
		super(options);
		this.useMatch = (opts) => {
			return useMatch({
				...opts,
				from: this.id
			});
		};
		this.useRouteContext = (opts) => {
			return useRouteContext({
				...opts,
				from: this.id
			});
		};
		this.useSearch = (opts) => {
			return useSearch({
				...opts,
				from: this.id
			});
		};
		this.useParams = (opts) => {
			return useParams({
				...opts,
				from: this.id
			});
		};
		this.useLoaderDeps = (opts) => {
			return useLoaderDeps({
				...opts,
				from: this.id
			});
		};
		this.useLoaderData = (opts) => {
			return useLoaderData({
				...opts,
				from: this.id
			});
		};
		this.useNavigate = () => {
			return useNavigate({ from: this.fullPath });
		};
		this.Link = import_react.forwardRef((props, ref) => {
			return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Link, {
				ref,
				from: this.fullPath,
				...props
			});
		});
	}
};
/**
* Creates a non-root Route instance for code-based routing.
*
* Use this to define a route that will be composed into a route tree
* (typically via a parent route's `addChildren`). If you're using file-based
* routing, prefer `createFileRoute`.
*
* @param options Route options (path, component, loader, context, etc.).
* @returns A Route instance to be attached to the route tree.
* @link https://tanstack.com/router/latest/docs/framework/react/api/router/createRouteFunction
*/
function createRoute(options) {
	return new Route$10(options);
}
var RootRoute = class extends BaseRootRoute {
	/**
	* @deprecated `RootRoute` is now an internal implementation detail. Use `createRootRoute()` instead.
	*/
	constructor(options) {
		super(options);
		this.useMatch = (opts) => {
			return useMatch({
				...opts,
				from: this.id
			});
		};
		this.useRouteContext = (opts) => {
			return useRouteContext({
				...opts,
				from: this.id
			});
		};
		this.useSearch = (opts) => {
			return useSearch({
				...opts,
				from: this.id
			});
		};
		this.useParams = (opts) => {
			return useParams({
				...opts,
				from: this.id
			});
		};
		this.useLoaderDeps = (opts) => {
			return useLoaderDeps({
				...opts,
				from: this.id
			});
		};
		this.useLoaderData = (opts) => {
			return useLoaderData({
				...opts,
				from: this.id
			});
		};
		this.useNavigate = () => {
			return useNavigate({ from: this.fullPath });
		};
		this.Link = import_react.forwardRef((props, ref) => {
			return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Link, {
				ref,
				from: this.fullPath,
				...props
			});
		});
	}
};
/**
* Creates a root Route instance used to build your route tree.
*
* Typically paired with `createRouter({ routeTree })`. If you need to require
* a typed router context, use `createRootRouteWithContext` instead.
*
* @param options Root route options (component, error, pending, etc.).
* @returns A root route instance.
* @link https://tanstack.com/router/latest/docs/framework/react/api/router/createRootRouteFunction
*/
function createRootRoute(options) {
	return new RootRoute(options);
}
// node_modules/@tanstack/react-router/dist/esm/fileRoute.js
/**
* Creates a file-based Route factory for a given path.
*
* Used by TanStack Router's file-based routing to associate a file with a
* route. The returned function accepts standard route options. In normal usage
* the `path` string is inserted and maintained by the `tsr` generator.
*
* @param path File path literal for the route (usually auto-generated).
* @returns A function that accepts Route options and returns a Route instance.
* @link https://tanstack.com/router/latest/docs/framework/react/api/router/createFileRouteFunction
*/
function createFileRoute(path) {
	return (options) => {
		const route = createRoute(options);
		route.isRoot = false;
		return route;
	};
}
// node_modules/@tanstack/react-router/dist/esm/lazyRouteComponent.js
/**
* Wrap a dynamic import to create a route component that supports
* `.preload()` and friendly reload-on-module-missing behavior.
*
* @param importer Function returning a module promise
* @param exportName Named export to use (default: `default`)
* @returns A lazy route component compatible with TanStack Router
* @link https://tanstack.com/router/latest/docs/framework/react/api/router/lazyRouteComponentFunction
*/
function lazyRouteComponent(importer, exportName) {
	let loadPromise;
	let comp;
	let error;
	const load = () => {
		if (!loadPromise) {
			error = void 0;
			loadPromise = importer().then((res) => {
				comp = res[exportName ?? "default"];
			}).catch((err) => {
				loadPromise = void 0;
				error = err;
			});
		}
		return loadPromise;
	};
	const lazyComp = function Lazy(props) {
		if (error) {
			if (isModuleNotFoundError(error) && false);
			throw error;
		}
		if (!comp) {
			if (reactUse) reactUse(load());
			else throw load();
		}
		return import_react.createElement(comp, props);
	};
	lazyComp.preload = load;
	return lazyComp;
}
// node_modules/@tanstack/react-router/dist/esm/routerStores.js
var getStoreFactory = (opts) => {
	return {
		createMutableStore: createNonReactiveMutableStore,
		createReadonlyStore: createNonReactiveReadonlyStore,
		batch: (fn) => fn()
	};
};
// node_modules/@tanstack/react-router/dist/esm/router.js
/**
* Creates a new Router instance for React.
*
* Pass the returned router to `RouterProvider` to enable routing.
* Notable options: `routeTree` (your route definitions) and `context`
* (required if the root route was created with `createRootRouteWithContext`).
*
* @param options Router options used to configure the router.
* @returns A Router instance to be provided to `RouterProvider`.
* @link https://tanstack.com/router/latest/docs/framework/react/api/router/createRouterFunction
*/
var createRouter = (options) => {
	return new Router(options);
};
var Router = class extends RouterCore {
	constructor(options) {
		super(options, getStoreFactory);
	}
};
// node_modules/@tanstack/react-router/dist/esm/useLocation.js
/**
* Read the current location from the router state with optional selection.
* Useful for subscribing to just the pieces of location you care about.
*
* Options:
* - `select`: Project the `location` object to a derived value
* - `structuralSharing`: Enable structural sharing for stable references
*
* @returns The current location (or selected value).
* @link https://tanstack.com/router/latest/docs/framework/react/api/router/useLocationHook
*/
function useLocation(opts) {
	const router = useRouter();
	{
		const location = router.stores.location.get();
		return opts?.select ? opts.select(location) : location;
	}
}
// node_modules/@tanstack/react-router/dist/esm/Asset.js
var noopScriptHandler = () => {};
function setScriptAttrs(script, attrs) {
	if (!attrs) return;
	for (const [key, value] of Object.entries(attrs)) if (key !== "suppressHydrationWarning" && value !== void 0 && value !== false) script.setAttribute(key, typeof value === "boolean" ? "" : String(value));
}
function Asset(asset) {
	const { attrs, children, nonce, preventScriptHoist } = asset;
	const innerHTML = import_react.useMemo(() => children === void 0 ? void 0 : { __html: children }, [children]);
	switch (asset.tag) {
		case "title": return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("title", {
			...attrs,
			suppressHydrationWarning: true,
			children
		});
		case "meta": return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("meta", {
			...attrs,
			suppressHydrationWarning: true
		});
		case "link": return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("link", {
			...attrs,
			precedence: attrs?.precedence ?? (attrs?.rel === "stylesheet" ? "default" : void 0),
			nonce,
			suppressHydrationWarning: true
		});
		case "style":
			if (asset.inlineCss && false);
			return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("style", {
				...attrs,
				dangerouslySetInnerHTML: innerHTML,
				nonce
			});
		case "script": return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Script, {
			attrs,
			preventScriptHoist,
			children
		});
		default: return null;
	}
}
function Script({ attrs, children, preventScriptHoist }) {
	useRouter();
	useHydrated();
	const innerHTML = import_react.useMemo(() => children === void 0 ? void 0 : { __html: children }, [children]);
	const dataScript = typeof attrs?.type === "string" && attrs.type !== "" && attrs.type !== "text/javascript" && attrs.type !== "module";
	import_react.useEffect(() => {
		if (dataScript) return;
		if (attrs?.src) {
			const link = document.createElement("a");
			link.href = attrs.src;
			const normSrc = link.href;
			for (const el of document.scripts) if (el.src === normSrc) return;
			const script = document.createElement("script");
			setScriptAttrs(script, attrs);
			document.head.appendChild(script);
			return () => script.remove();
		}
		if (typeof children === "string") {
			const typeAttr = typeof attrs?.type === "string" ? attrs.type : "text/javascript";
			const nonceAttr = typeof attrs?.nonce === "string" ? attrs.nonce : void 0;
			for (const el of document.scripts) {
				if (el.hasAttribute("src")) continue;
				const sType = el.getAttribute("type") ?? "text/javascript";
				const sNonce = el.getAttribute("nonce") ?? void 0;
				if (el.textContent === children && sType === typeAttr && sNonce === nonceAttr) return;
			}
			const script = document.createElement("script");
			script.textContent = children;
			setScriptAttrs(script, attrs);
			document.head.appendChild(script);
			return () => script.remove();
		}
	}, [
		attrs,
		children,
		dataScript
	]);
	if (attrs?.src) {
		if (!preventScriptHoist) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("script", {
			...attrs,
			suppressHydrationWarning: true
		});
		return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("script", {
			...attrs,
			onLoad: noopScriptHandler,
			suppressHydrationWarning: true
		});
	}
	if (typeof children === "string") return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("script", {
		...attrs,
		dangerouslySetInnerHTML: innerHTML,
		suppressHydrationWarning: true
	});
	return null;
}
// node_modules/@tanstack/react-router/dist/esm/headContentUtils.js
function buildTagsFromMatches(router, nonce, matches, assetCrossOrigin) {
	matches = _getAssetMatches(matches);
	const routeMeta = matches.map((match) => match.meta).filter((meta) => meta !== void 0);
	const resultMeta = [];
	const metaByAttribute = {};
	let title;
	for (let i = routeMeta.length - 1; i >= 0; i--) {
		const metas = routeMeta[i];
		for (let j = metas.length - 1; j >= 0; j--) {
			const m = metas[j];
			if (!m) continue;
			if (m.title) {
				if (!title) title = {
					tag: "title",
					children: m.title
				};
			} else if ("script:ld+json" in m) try {
				const json = JSON.stringify(m["script:ld+json"]);
				resultMeta.push({
					tag: "script",
					attrs: { type: "application/ld+json" },
					children: escapeHtml(json)
				});
			} catch {}
			else {
				const attribute = m.name ?? m.property;
				if (attribute) {
					if (metaByAttribute[attribute]) continue;
					else metaByAttribute[attribute] = true;
				}
				resultMeta.push({
					tag: "meta",
					attrs: {
						...m,
						nonce
					}
				});
			}
		}
	}
	if (title) resultMeta.push(title);
	if (nonce) resultMeta.push({
		tag: "meta",
		attrs: {
			property: "csp-nonce",
			content: nonce
		}
	});
	resultMeta.reverse();
	const constructedLinks = matches.flatMap((match) => match.links ?? []).filter((link) => link !== void 0).map((link) => ({
		tag: "link",
		attrs: {
			...link,
			nonce
		}
	}));
	const manifest = router.ssr?.manifest;
	const manifestCssTags = [];
	if (manifest) {
		matches.forEach((match) => {
			(manifest.routes[match.routeId]?.css)?.forEach((link) => {
				const resolvedLink = resolveManifestCssLink(link);
				manifestCssTags.push({
					tag: "link",
					attrs: {
						rel: "stylesheet",
						...resolvedLink,
						crossOrigin: getAssetCrossOrigin(assetCrossOrigin, "stylesheet") ?? resolvedLink.crossOrigin,
						suppressHydrationWarning: true,
						nonce
					}
				});
			});
		});
		if (manifest.inlineStyle) manifestCssTags.push({
			tag: "style",
			attrs: {
				...manifest.inlineStyle.attrs,
				nonce
			},
			children: manifest.inlineStyle.children,
			inlineCss: true
		});
	}
	const preloadLinks = [];
	if (manifest) matches.forEach((match) => {
		manifest.routes[match.routeId]?.preloads?.forEach((preload) => {
			preloadLinks.push({
				tag: "link",
				attrs: {
					...getScriptPreloadAttrs(manifest, preload, assetCrossOrigin),
					nonce
				}
			});
		});
	});
	const styles = matches.flatMap((match) => match.styles ?? []).filter((style) => style !== void 0).map(({ children, ...attrs }) => ({
		tag: "style",
		attrs: {
			...attrs,
			nonce
		},
		children
	}));
	const headScripts = matches.flatMap((match) => match.headScripts ?? []).filter((script) => script !== void 0).map(({ children, ...script }) => ({
		tag: "script",
		attrs: {
			...script,
			nonce
		},
		children
	}));
	const tags = [];
	appendUniqueUserTags(tags, resultMeta);
	tags.push(...preloadLinks);
	appendUniqueUserTags(tags, constructedLinks);
	tags.push(...manifestCssTags);
	appendUniqueUserTags(tags, styles);
	appendUniqueUserTags(tags, headScripts);
	return tags;
}
/**
* Build the head/link/meta/script tags from the renderable presented prefix.
* Used internally by `HeadContent`.
*/
var useTags = (assetCrossOrigin) => {
	const router = useRouter();
	return buildTagsFromMatches(router, router.options.ssr?.nonce, router.stores.matches.get(), assetCrossOrigin);
};
// node_modules/@tanstack/react-router/dist/esm/HeadContent.js
/**
* Render route-managed head tags (title, meta, links, styles, head scripts).
* Place inside the document head of your app shell.
* @link https://tanstack.com/router/latest/docs/framework/react/guide/document-head-management
*/
function HeadContent(props) {
	const tags = useTags(props.assetCrossOrigin);
	const nonce = useRouter().options.ssr?.nonce;
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(import_jsx_runtime.Fragment, { children: tags.map((tag) => /* @__PURE__ */ (0, import_react.createElement)(Asset, {
		...tag,
		key: `tsr-meta-${JSON.stringify(tag)}`,
		nonce
	})) });
}
// node_modules/@tanstack/react-router/dist/esm/Scripts.js
var routeScriptAttrs = { suppressHydrationWarning: true };
/**
* Render body script tags collected from route matches and SSR manifests.
* During streaming SSR, `<Scripts>` marks where late hydration scripts may
* begin to be inserted.
*/
var Scripts = () => {
	const router = useRouter();
	const nonce = router.options.ssr?.nonce;
	const getParts = (matches) => {
		const parts = getSsrBodyScriptParts(matches, router.ssr?.manifest, nonce, routeScriptAttrs);
		for (const script of parts[1]) if (typeof script.attrs?.src === "string") {
			const scriptWithHoist = script;
			scriptWithHoist.preventScriptHoist = true;
		}
		return parts;
	};
	return renderScripts(composeSsrBodyScripts(getParts(router.stores.matches.get()), router.serverSsr?.takeInitialHydrationScriptTags()));
};
function renderScripts(scripts) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(import_jsx_runtime.Fragment, { children: scripts.map((asset, i) => /* @__PURE__ */ (0, import_react.createElement)(Asset, {
		...asset,
		key: `tsr-scripts-${asset.tag}-${i}`
	})) });
}
// src/components/ui.tsx
/** The narrow column the signed-in pages sit in. */
function Page({ children, centered = false }) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
		className: `mx-auto w-full max-w-xl px-4 pb-10 ${centered ? "pt-8 sm:pt-20" : "pt-5"}`,
		children
	});
}
function Card({ children, className = "" }) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("section", {
		className: `raised rounded-xl bg-paper p-4 ${className}`,
		children
	});
}
function Button({ variant = "primary", busy = false, disabled, className = "", children, ...rest }) {
	const look = {
		primary: "pressable min-h-10 px-4 bg-blue text-white hover:bg-blue-deep",
		plain: "pressable min-h-10 px-4 bg-blue-wash text-ink hover:bg-blue-tint",
		quiet: "min-h-6 text-blue underline-offset-4 hover:text-blue-deep hover:underline"
	}[variant];
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
		...rest,
		disabled: disabled || busy,
		className: `inline-flex cursor-pointer items-center justify-center rounded-lg font-semibold disabled:cursor-not-allowed disabled:opacity-60 ${look} ${className}`,
		children: busy ? "One sec…" : children
	});
}
function Field({ label, quietLabel, className = "", ...rest }) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
		className: "block w-full",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
			className: quietLabel ? "sr-only" : "mb-1 block text-[13px] font-semibold",
			children: label
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
			...rest,
			className: `min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base placeholder:text-ink-soft ${className}`
		})]
	});
}
/** Something to send, such as a link, under what it's for, with a button
* that copies it. Its `data-` attributes go on the box. */
function CopyBox({ heading, text, ...data }) {
	const [copied, setCopied] = (0, import_react.useState)(null);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "rounded-lg bg-mint-wash p-3 text-sm",
		...data,
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "font-semibold",
			children: heading
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "mt-1.5 flex flex-wrap items-center gap-2",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("code", {
				className: "min-w-0 flex-1 rounded bg-paper px-2 py-1 font-mono text-[12px] break-all",
				children: text
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				type: "button",
				variant: "plain",
				onClick: () => void navigator.clipboard.writeText(text).then(() => setCopied(text)).catch(() => setCopied(null)),
				children: copied === text ? "Copied" : "Copy"
			})]
		})]
	});
}
/** A problem to fix, shown next to the form that caused it. */
function Problem({ children }) {
	if (!children) return null;
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
		role: "alert",
		className: "mt-2 rounded-lg bg-coral-wash px-3 py-2 text-sm font-medium text-coral",
		children
	});
}
// src/lib/chat-session.ts
/** The chats opened in this tab, by person and workspace. */
var chats = /* @__PURE__ */ new Map();
var chatsFor;
function chatsForUser(userId) {
	if (chatsFor !== userId) forgetChats();
	chatsFor = userId;
	if (typeof window !== "undefined" && !askingBeforeLeaving) {
		askingBeforeLeaving = true;
		window.addEventListener("beforeunload", (event) => {
			if (![...chats.values()].some((one) => one.busy())) return;
			event.preventDefault();
			event.returnValue = "";
		});
	}
	return chats;
}
var askingBeforeLeaving = false;
/** Closes and forgets every chat in this tab, as signing out does. */
function forgetChats() {
	for (const chat of chats.values()) chat.endSession("signed-out");
	chats.clear();
	chatsFor = void 0;
}
/** Forgets every draft kept in this browser, as signing out does. */
function forgetDrafts() {
	try {
		for (const key of Object.keys(localStorage)) if (key.startsWith("yaklet:draft:")) localStorage.removeItem(key);
	} catch {}
}
// src/lib/links.ts
function readTarget(v) {
	if (typeof v !== "string") return;
	const m = /^([\w-]{1,128})\.([1-9]\d{0,15})(?:\.([1-9]\d{0,15}))?$/.exec(v);
	if (!m || !Number.isSafeInteger(+m[2]) || m[3] && (!Number.isSafeInteger(+m[3]) || +m[3] >= +m[2])) return;
	return {
		channel_id: m[1],
		id: +m[2],
		parent_id: m[3] ? +m[3] : void 0
	};
}
function messagePath(workspace, m) {
	return "/w/" + encodeURIComponent(workspace) + "?at=" + [
		m.channel_id,
		m.id,
		m.parent_id
	].filter(Boolean).join(".");
}
function safeReturn(path) {
	if (typeof path !== "string" || !/^\/w\/[\w-]+\?at=[\w.-]+$/.test(path) || !readTarget(path.split("=")[1])) return "/";
	return path;
}
// src/lib/desktop.ts
function desktopTarget(search, embedded) {
	if (!embedded) return;
	const query = new URLSearchParams(search);
	const tool = query.get("desktop");
	const room = query.get("room");
	const message = readTarget(query.get("at"));
	if (tool === "inbox" || tool === "library" || tool === "migration" || tool === "usage") return { tool };
	if ((tool === "chat" || tool === "checklist" || tool === "call") && room && /^[\w-]{1,128}$/.test(room)) {
		const id = query.get("thread");
		if (id === null) return {
			tool,
			room
		};
		const parent = readTarget(room + "." + id);
		if (tool === "chat" && parent && !parent.parent_id) return {
			tool,
			room,
			thread: parent.id
		};
		return;
	}
	if (tool === "actions" && message) return {
		tool,
		message
	};
}
function mobileAppearance(agent) {
	return /(?:^| )YakletMobile\/1 (system|light|dark|tokyo)$/.exec(agent)?.[1];
}
function desktop() {
	return typeof window !== "undefined" && (window.yakletDesktop === true || !!mobileAppearance(window.navigator.userAgent));
}
var launch = () => desktopTarget(location.search, desktop());
// node_modules/@tanstack/start-server-core/dist/esm/createSsrRpc.js
var createSsrRpc = (functionId) => {
	const url = "/_serverFn/" + functionId;
	const serverFnMeta = { id: functionId };
	const fn = async (...args) => {
		return (await getServerFnById(functionId, { origin: "server" }))(...args);
	};
	return Object.assign(fn, {
		url,
		serverFnMeta,
		[TSS_SERVER_FUNCTION]: true
	});
};
// src/server/yaklet.ts
/**
* Deployed, the web app reaches the API Worker over its service binding,
* which never leaves Cloudflare. In local development the two dev servers
* are separate processes, so it calls the API's local address instead.
*/
/** Sends one request to the API on behalf of the visitor. */
/** Runs an action and turns any failure into a message to show. */
/**
* Reads something a page needs before it can show anything. A success or a
* refusal (4xx) comes back. Anything else, such as no answer at all or a 5xx
* during a deploy, is thrown, and the page says the server can't be reached.
*/
var text = (value) => typeof value === "string" ? value : "";
var getServerInfo = createServerFn({ method: "GET" }).handler(createSsrRpc("7dab2b37bd2afcd7075c5bca23ec6cb1601e09e78d4b9ffbe893a67d387a43e2"));
/**
* The signed-in person with their workspaces and invites, or null when
* nobody is signed in. Throws when the API can't tell, so an outage or a
* deploy never looks like being signed out.
*/
var getMe = createServerFn({ method: "GET" }).handler(createSsrRpc("0b9daaf4f2a4838e9b05b8c6fcd351fc2b0574fd3ca171d17a813f0607d56818"));
var requestCode = createServerFn({ method: "POST" }).validator((data) => ({ email: text(data?.email) })).handler(createSsrRpc("035f055ca6e77062ccbf34cfb79c8db3f2001acb1d5ccd9762f2e20685b1846c"));
var verifyCode = createServerFn({ method: "POST" }).validator((data) => ({
	email: text(data?.email),
	code: text(data?.code)
})).handler(createSsrRpc("8cc5aeec62c114961486184b8840f576cfefae7d5efc2b6c0c5dfa023134b6d2"));
/** Signs in with a session the API gave, keeping it in the cookie. */
/** Signs in with a sign-in link someone made, or the token in one. */
var signInWithLink = createServerFn({ method: "POST" }).validator((data) => ({ link: text(data?.link) })).handler(createSsrRpc("cefeae9198b96065dde5199c0a24a755b17470e4bddeb57d8a40412944d8f7a9"));
/** Whose account a sign-in link is for, without using it. */
var peekSignInLink = createServerFn({ method: "POST" }).validator((data) => ({ link: text(data?.link) })).handler(createSsrRpc("fb22c6fd597c5aeee5a1419f3ba532cd914299db670d084c5441212f0cca1636"));
/** Signs in with the server's setup link, as `email`. */
var setUpServer = createServerFn({ method: "POST" }).validator((data) => ({
	token: text(data?.token),
	email: text(data?.email)
})).handler(createSsrRpc("2626c3d6be8992c80a2aed8a497fe7331c5b89e94c90cfc2bead8c72a19e6086"));
/** A sign-in link for yourself, to sign in on another device. */
var makeOwnLink = createServerFn({ method: "POST" }).handler(createSsrRpc("2e0360c746aa454e5b6e959716ea81c454894e22078cd41071054480f5934045"));
/** A sign-in link for someone in the workspace, by an owner or admin. */
var makeMemberLink = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	userId: text(data?.userId)
})).handler(createSsrRpc("da42ee7d0c2135763d0a9db2d27deafcb87a582b45c0f9798e61ab96e2d8de56"));
var signOut = createServerFn({ method: "POST" }).handler(createSsrRpc("bce137231c0f1dee391ce12b983e2d4f795178b9f03bcb016595978e60ae932e"));
var updateName = createServerFn({ method: "POST" }).validator((data) => ({ name: text(data?.name) })).handler(createSsrRpc("0803358a4cbf1f8548ca38250c873225ba88cd2ed42163d5c3be95849696fd41"));
/** Whether you're emailed about direct messages and mentions you miss. */
var setEmailMissed = createServerFn({ method: "POST" }).validator((data) => ({ email_missed: data?.on === true })).handler(createSsrRpc("868feba9f436f15a2e815a8c8d4f3f4537181a56f8a98dcc78195359703b7437"));
var createWorkspace = createServerFn({ method: "POST" }).validator((data) => ({ name: text(data?.name) })).handler(createSsrRpc("7d0b31bed93cf534979cc006739286e0337b82cb4f57092f96d70ee7c44e5d3f"));
var acceptInvite = createServerFn({ method: "POST" }).validator((data) => ({ inviteId: text(data?.inviteId) })).handler(createSsrRpc("ce567cb16987b82ad8f8b21a4828ea478d8bdfc0f306b3d51abded1bb125bd87"));
/** Members of a workspace, plus its pending invites for owners and admins. */
var getWorkspace = createServerFn({ method: "GET" }).validator((data) => ({ workspaceId: text(data?.workspaceId) })).handler(createSsrRpc("91eae81cace1870a5105c436d91fe64f272fa64fed95b60fe4b63f4d83e5db1f"));
/** What the Integrations page shows: web search, models, the vault and
* what's deployed, with people's names for who set what. */
var getIntegrations = createServerFn({ method: "GET" }).validator((data) => ({ workspaceId: text(data?.workspaceId) })).handler(createSsrRpc("0e6ad624e69f424b8061e79bd78c41f321f4be7b7ea2765fd01c6bbd335cb273"));
var plainId = (value) => typeof value === "string" && /^[A-Za-z0-9_-]+$/.test(value) ? value : "";
/** Adds an app; its token comes back this once. Owners and admins only. */
var createApp = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	name: text(data?.name),
	about: text(data?.about),
	scopes: Array.isArray(data?.scopes) ? data.scopes.map(text) : []
})).handler(createSsrRpc("ff431cd1a2ee7e7ecb68ab0bd5e4cca73eb36f80f9d9f18a283e30aebb91520d"));
/** Changes what an app's token may do. Owners and admins only. */
var setAppScopes = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	appId: plainId(data?.appId),
	scopes: Array.isArray(data?.scopes) ? data.scopes.map(text) : []
})).handler(createSsrRpc("b5901d8960d85f0eee7de0866bdbe91c34e76c640960e4d62d497326171c401a"));
/** Removes an app: its token and webhooks stop working. */
var removeApp = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	appId: plainId(data?.appId)
})).handler(createSsrRpc("1a3b7de89c794e803970251a01155a032edd1266824b747f4c57e9c3cf7fffea"));
/** A new token for an app, this once; the old one stops working. */
var newAppToken = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	appId: plainId(data?.appId)
})).handler(createSsrRpc("ee526fe525c07334d7db1fbf513d6dbda5ade598001b517a4fe666f4673ba8ee"));
/** Adds an incoming webhook for a channel; its address comes back once. */
var addWebhook = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	appId: plainId(data?.appId),
	channelId: text(data?.channelId)
})).handler(createSsrRpc("5a737352278d6a0ce0fa014a0058deb9125254ae0bc69fa9c0f8b9160c7ddb49"));
/** A new address for a webhook, this once; the old one stops working. */
var newWebhookAddress = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	appId: plainId(data?.appId),
	hookId: plainId(data?.hookId)
})).handler(createSsrRpc("1de7181671b85c406abdd14b87cee4d68bbc88263ea144c0025b6a22398df7d1"));
var removeWebhook = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	appId: plainId(data?.appId),
	hookId: plainId(data?.hookId)
})).handler(createSsrRpc("d2c59a0e63e9ed133b58cb79b6da1c9b5399840c4388d0510f47cd402bda7c9b"));
/** Turns the workspace's AI features on or off: what's left out stays as
* it is. Owners and admins only. */
var setAi = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	agents: typeof data?.agents === "boolean" ? data.agents : void 0,
	voice: typeof data?.voice === "boolean" ? data.voice : void 0
})).handler(createSsrRpc("04fbf207d855f9521e54fa7ad35b749cb48dc7bb7c9e06e13cbd027698aee61f"));
/** What's left to spend at each service the workspace uses with its own
* key, as each says: owners and admins. Asked after the page shows, as
* the services can take a few seconds. */
var getBalances = createServerFn({ method: "GET" }).validator((data) => ({ workspaceId: text(data?.workspaceId) })).handler(createSsrRpc("f60f2ffbcc9b4d18694b7e3e4c8b547cab8641f08cff2b68468498108c6431be"));
/** Changes where the workspace's agents get models. Owners and admins only. */
var setModels = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	source: [
		"off",
		"provided",
		"own"
	].includes(data?.source) ? data.source : "off",
	gateway: [
		"open_router",
		"vercel",
		"cloudflare"
	].includes(data?.gateway) ? data.gateway : void 0,
	key: data?.key ? text(data.key) : void 0,
	account: data?.account ? text(data.account) : void 0,
	gatewayId: data?.gatewayId ? text(data.gatewayId) : void 0,
	monthlyTokens: typeof data?.monthlyTokens === "number" && Number.isFinite(data.monthlyTokens) && data.monthlyTokens >= 0 ? Math.floor(data.monthlyTokens) : void 0
})).handler(createSsrRpc("d9401aeb7c962bab5000e0c0cfb90d506b4fa7fa31c0e19726bfdee7556ffbac"));
/** Turns web search on or off for the workspace's agents, changes whose
* TinyFish key it uses, or what agents may do with it. Owners and admins
* only. */
var setWebTools = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	source: [
		"off",
		"provided",
		"own"
	].includes(data?.source) ? data.source : "off",
	key: data?.key ? text(data.key) : void 0,
	search: typeof data?.search === "boolean" ? data.search : void 0,
	pages: typeof data?.pages === "boolean" ? data.pages : void 0
})).handler(createSsrRpc("d9e7d80e0384b9f1155347ac0ac1fcdd4c0b95fe7ba54c9eb98625889d79aafb"));
/** The vault's names for the Cloudflare integration's token and account,
* as wrangler and Sites look for them. */
/** Sets up Cloudflare: its token, and the account if the token reaches
* more than one, kept in the vault by the names its tools look for. A new
* one is for owners' and admins' agents; one there keeps who may use it.
* The token is saved first: if the account then isn't, it says why.
* Owners and admins only. */
var setCloudflare = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	token: text(data?.token).trim(),
	account: data?.account ? text(data.account).trim() : void 0
})).handler(createSsrRpc("23d80060f6aa2c2685ced5b606d3b6b3e4ad5221eb59a4dd75cefc0a64725fd2"));
/** Takes the Cloudflare integration's token and account out of the vault.
* Owners and admins only. */
var removeCloudflare = createServerFn({ method: "POST" }).validator((data) => ({ workspaceId: text(data?.workspaceId) })).handler(createSsrRpc("063542a77c9cc37e8575754be5e253145765e47038584e1bc7794931bba43d59"));
/** Adds a secret to the vault or changes one. Owners and admins only. */
var setSecret = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	name: text(data?.name),
	value: text(data?.value),
	add: data?.add ? { note: text(data.add.note) } : void 0
})).handler(createSsrRpc("8685ac15717d077eaa1f09f8813e3ccc44f7bcdea31d1fb15a5cb3692e31bade"));
/** Takes a secret out of the vault. Owners and admins only. */
var removeSecret = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	name: text(data?.name)
})).handler(createSsrRpc("421039d1b18f3b0038fc97743bec141e7e44dfcf83d7452c9a352a15c80c98e9"));
var createInvite = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	email: text(data?.email),
	guest: data?.guest ? {
		channel_ids: Array.isArray(data.guest.channel_ids) ? data.guest.channel_ids.map(text) : [],
		single_channel: data.guest.single_channel === true,
		until_ms: typeof data.guest.until_ms === "number" ? data.guest.until_ms : void 0
	} : void 0
})).handler(createSsrRpc("7c00da733f9562ce074a04051a1ff02ce9bff04212d8e601c260a042580765b4"));
var revokeInvite = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	inviteId: text(data?.inviteId)
})).handler(createSsrRpc("05e3fb6d796226a0ad4cfa25d46d145fff9f8f6c498281a4c2ddceb7f3fed812"));
/** Gives someone another role. Owners only. */
var updateMember = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	userId: text(data?.userId),
	role: text(data?.role)
})).handler(createSsrRpc("5fcb87851d588cf17f5b28e0ea6a109838532a7ff1f97ce4734894ba8a514cad"));
/** Hands a workspace's primary ownership to someone in it. Its primary owner only. */
var transferOwnership = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	userId: text(data?.userId)
})).handler(createSsrRpc("acc29ee1456959a872a3af6b0b821649049bba25a652c29b0fb7e103a07f1696"));
/** Removes someone from a workspace. Owners anyone else, admins members. */
var removeMember = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	userId: text(data?.userId)
})).handler(createSsrRpc("a59a5f5f3417d9e9522a4078d14d02bd079fd489956af85161e6a4ef2765cb22"));
/** Changes who can invite people. Owners and admins only. */
var updateWorkspace = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	membersCanInvite: data?.membersCanInvite === true
})).handler(createSsrRpc("7d61c1984b3db550ea6c95cd1dfa74969fba769bad827a83d908ad8f093b5f21"));
// src/components/RouteError.tsx
/**
* Shown in place of a page that couldn't load. Usually the API is down or
* mid-deploy, so it offers to try again and leaves the session alone.
*/
function RouteError({ error }) {
	const router = useRouter();
	const [busy, setBusy] = (0, import_react.useState)(false);
	const unreachable = error instanceof Error && error.message === "Can’t reach the yaklet server right now. Try again in a moment.";
	async function retry() {
		setBusy(true);
		try {
			await router.invalidate();
		} finally {
			setBusy(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Page, {
		centered: true,
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
			className: "mx-auto max-w-sm",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				role: "alert",
				className: "text-[15px] font-semibold",
				children: unreachable ? UNREACHABLE : SOMETHING_WRONG
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				busy,
				onClick: retry,
				className: "mt-4 w-full",
				children: "Try again"
			})]
		})
	});
}
// node_modules/qrcode.react/lib/esm/index.js
var __defProp = Object.defineProperty;
var __getOwnPropSymbols = Object.getOwnPropertySymbols;
var __hasOwnProp = Object.prototype.hasOwnProperty;
var __propIsEnum = Object.prototype.propertyIsEnumerable;
var __defNormalProp = (obj, key, value) => key in obj ? __defProp(obj, key, {
	enumerable: true,
	configurable: true,
	writable: true,
	value
}) : obj[key] = value;
var __spreadValues = (a, b) => {
	for (var prop in b || (b = {})) if (__hasOwnProp.call(b, prop)) __defNormalProp(a, prop, b[prop]);
	if (__getOwnPropSymbols) {
		for (var prop of __getOwnPropSymbols(b)) if (__propIsEnum.call(b, prop)) __defNormalProp(a, prop, b[prop]);
	}
	return a;
};
var __objRest = (source, exclude) => {
	var target = {};
	for (var prop in source) if (__hasOwnProp.call(source, prop) && exclude.indexOf(prop) < 0) target[prop] = source[prop];
	if (source != null && __getOwnPropSymbols) {
		for (var prop of __getOwnPropSymbols(source)) if (exclude.indexOf(prop) < 0 && __propIsEnum.call(source, prop)) target[prop] = source[prop];
	}
	return target;
};
/**
* @license QR Code generator library (TypeScript)
* Copyright (c) Project Nayuki.
* SPDX-License-Identifier: MIT
*/
var qrcodegen;
((qrcodegen2) => {
	const _QrCode = class _QrCode {
		constructor(version, errorCorrectionLevel, dataCodewords, msk) {
			this.version = version;
			this.errorCorrectionLevel = errorCorrectionLevel;
			this.modules = [];
			this.isFunction = [];
			if (version < _QrCode.MIN_VERSION || version > _QrCode.MAX_VERSION) throw new RangeError("Version value out of range");
			if (msk < -1 || msk > 7) throw new RangeError("Mask value out of range");
			this.size = version * 4 + 17;
			let row = [];
			for (let i = 0; i < this.size; i++) row.push(false);
			for (let i = 0; i < this.size; i++) {
				this.modules.push(row.slice());
				this.isFunction.push(row.slice());
			}
			this.drawFunctionPatterns();
			const allCodewords = this.addEccAndInterleave(dataCodewords);
			this.drawCodewords(allCodewords);
			if (msk == -1) {
				let minPenalty = 1e9;
				for (let i = 0; i < 8; i++) {
					this.applyMask(i);
					this.drawFormatBits(i);
					const penalty = this.getPenaltyScore();
					if (penalty < minPenalty) {
						msk = i;
						minPenalty = penalty;
					}
					this.applyMask(i);
				}
			}
			assert(0 <= msk && msk <= 7);
			this.mask = msk;
			this.applyMask(msk);
			this.drawFormatBits(msk);
			this.isFunction = [];
		}
		static encodeText(text, ecl) {
			const segs = qrcodegen2.QrSegment.makeSegments(text);
			return _QrCode.encodeSegments(segs, ecl);
		}
		static encodeBinary(data, ecl) {
			const seg = qrcodegen2.QrSegment.makeBytes(data);
			return _QrCode.encodeSegments([seg], ecl);
		}
		static encodeSegments(segs, ecl, minVersion = 1, maxVersion = 40, mask = -1, boostEcl = true) {
			if (!(_QrCode.MIN_VERSION <= minVersion && minVersion <= maxVersion && maxVersion <= _QrCode.MAX_VERSION) || mask < -1 || mask > 7) throw new RangeError("Invalid value");
			let version;
			let dataUsedBits;
			for (version = minVersion;; version++) {
				const dataCapacityBits2 = _QrCode.getNumDataCodewords(version, ecl) * 8;
				const usedBits = QrSegment.getTotalBits(segs, version);
				if (usedBits <= dataCapacityBits2) {
					dataUsedBits = usedBits;
					break;
				}
				if (version >= maxVersion) throw new RangeError("Data too long");
			}
			for (const newEcl of [
				_QrCode.Ecc.MEDIUM,
				_QrCode.Ecc.QUARTILE,
				_QrCode.Ecc.HIGH
			]) if (boostEcl && dataUsedBits <= _QrCode.getNumDataCodewords(version, newEcl) * 8) ecl = newEcl;
			let bb = [];
			for (const seg of segs) {
				appendBits(seg.mode.modeBits, 4, bb);
				appendBits(seg.numChars, seg.mode.numCharCountBits(version), bb);
				for (const b of seg.getData()) bb.push(b);
			}
			assert(bb.length == dataUsedBits);
			const dataCapacityBits = _QrCode.getNumDataCodewords(version, ecl) * 8;
			assert(bb.length <= dataCapacityBits);
			appendBits(0, Math.min(4, dataCapacityBits - bb.length), bb);
			appendBits(0, (8 - bb.length % 8) % 8, bb);
			assert(bb.length % 8 == 0);
			for (let padByte = 236; bb.length < dataCapacityBits; padByte ^= 253) appendBits(padByte, 8, bb);
			let dataCodewords = [];
			while (dataCodewords.length * 8 < bb.length) dataCodewords.push(0);
			bb.forEach((b, i) => dataCodewords[i >>> 3] |= b << 7 - (i & 7));
			return new _QrCode(version, ecl, dataCodewords, mask);
		}
		getModule(x, y) {
			return 0 <= x && x < this.size && 0 <= y && y < this.size && this.modules[y][x];
		}
		getModules() {
			return this.modules;
		}
		drawFunctionPatterns() {
			for (let i = 0; i < this.size; i++) {
				this.setFunctionModule(6, i, i % 2 == 0);
				this.setFunctionModule(i, 6, i % 2 == 0);
			}
			this.drawFinderPattern(3, 3);
			this.drawFinderPattern(this.size - 4, 3);
			this.drawFinderPattern(3, this.size - 4);
			const alignPatPos = this.getAlignmentPatternPositions();
			const numAlign = alignPatPos.length;
			for (let i = 0; i < numAlign; i++) for (let j = 0; j < numAlign; j++) if (!(i == 0 && j == 0 || i == 0 && j == numAlign - 1 || i == numAlign - 1 && j == 0)) this.drawAlignmentPattern(alignPatPos[i], alignPatPos[j]);
			this.drawFormatBits(0);
			this.drawVersion();
		}
		drawFormatBits(mask) {
			const data = this.errorCorrectionLevel.formatBits << 3 | mask;
			let rem = data;
			for (let i = 0; i < 10; i++) rem = rem << 1 ^ (rem >>> 9) * 1335;
			const bits = (data << 10 | rem) ^ 21522;
			assert(bits >>> 15 == 0);
			for (let i = 0; i <= 5; i++) this.setFunctionModule(8, i, getBit(bits, i));
			this.setFunctionModule(8, 7, getBit(bits, 6));
			this.setFunctionModule(8, 8, getBit(bits, 7));
			this.setFunctionModule(7, 8, getBit(bits, 8));
			for (let i = 9; i < 15; i++) this.setFunctionModule(14 - i, 8, getBit(bits, i));
			for (let i = 0; i < 8; i++) this.setFunctionModule(this.size - 1 - i, 8, getBit(bits, i));
			for (let i = 8; i < 15; i++) this.setFunctionModule(8, this.size - 15 + i, getBit(bits, i));
			this.setFunctionModule(8, this.size - 8, true);
		}
		drawVersion() {
			if (this.version < 7) return;
			let rem = this.version;
			for (let i = 0; i < 12; i++) rem = rem << 1 ^ (rem >>> 11) * 7973;
			const bits = this.version << 12 | rem;
			assert(bits >>> 18 == 0);
			for (let i = 0; i < 18; i++) {
				const color = getBit(bits, i);
				const a = this.size - 11 + i % 3;
				const b = Math.floor(i / 3);
				this.setFunctionModule(a, b, color);
				this.setFunctionModule(b, a, color);
			}
		}
		drawFinderPattern(x, y) {
			for (let dy = -4; dy <= 4; dy++) for (let dx = -4; dx <= 4; dx++) {
				const dist = Math.max(Math.abs(dx), Math.abs(dy));
				const xx = x + dx;
				const yy = y + dy;
				if (0 <= xx && xx < this.size && 0 <= yy && yy < this.size) this.setFunctionModule(xx, yy, dist != 2 && dist != 4);
			}
		}
		drawAlignmentPattern(x, y) {
			for (let dy = -2; dy <= 2; dy++) for (let dx = -2; dx <= 2; dx++) this.setFunctionModule(x + dx, y + dy, Math.max(Math.abs(dx), Math.abs(dy)) != 1);
		}
		setFunctionModule(x, y, isDark) {
			this.modules[y][x] = isDark;
			this.isFunction[y][x] = true;
		}
		addEccAndInterleave(data) {
			const ver = this.version;
			const ecl = this.errorCorrectionLevel;
			if (data.length != _QrCode.getNumDataCodewords(ver, ecl)) throw new RangeError("Invalid argument");
			const numBlocks = _QrCode.NUM_ERROR_CORRECTION_BLOCKS[ecl.ordinal][ver];
			const blockEccLen = _QrCode.ECC_CODEWORDS_PER_BLOCK[ecl.ordinal][ver];
			const rawCodewords = Math.floor(_QrCode.getNumRawDataModules(ver) / 8);
			const numShortBlocks = numBlocks - rawCodewords % numBlocks;
			const shortBlockLen = Math.floor(rawCodewords / numBlocks);
			let blocks = [];
			const rsDiv = _QrCode.reedSolomonComputeDivisor(blockEccLen);
			for (let i = 0, k = 0; i < numBlocks; i++) {
				let dat = data.slice(k, k + shortBlockLen - blockEccLen + (i < numShortBlocks ? 0 : 1));
				k += dat.length;
				const ecc = _QrCode.reedSolomonComputeRemainder(dat, rsDiv);
				if (i < numShortBlocks) dat.push(0);
				blocks.push(dat.concat(ecc));
			}
			let result = [];
			for (let i = 0; i < blocks[0].length; i++) blocks.forEach((block, j) => {
				if (i != shortBlockLen - blockEccLen || j >= numShortBlocks) result.push(block[i]);
			});
			assert(result.length == rawCodewords);
			return result;
		}
		drawCodewords(data) {
			if (data.length != Math.floor(_QrCode.getNumRawDataModules(this.version) / 8)) throw new RangeError("Invalid argument");
			let i = 0;
			for (let right = this.size - 1; right >= 1; right -= 2) {
				if (right == 6) right = 5;
				for (let vert = 0; vert < this.size; vert++) for (let j = 0; j < 2; j++) {
					const x = right - j;
					const y = (right + 1 & 2) == 0 ? this.size - 1 - vert : vert;
					if (!this.isFunction[y][x] && i < data.length * 8) {
						this.modules[y][x] = getBit(data[i >>> 3], 7 - (i & 7));
						i++;
					}
				}
			}
			assert(i == data.length * 8);
		}
		applyMask(mask) {
			if (mask < 0 || mask > 7) throw new RangeError("Mask value out of range");
			for (let y = 0; y < this.size; y++) for (let x = 0; x < this.size; x++) {
				let invert;
				switch (mask) {
					case 0:
						invert = (x + y) % 2 == 0;
						break;
					case 1:
						invert = y % 2 == 0;
						break;
					case 2:
						invert = x % 3 == 0;
						break;
					case 3:
						invert = (x + y) % 3 == 0;
						break;
					case 4:
						invert = (Math.floor(x / 3) + Math.floor(y / 2)) % 2 == 0;
						break;
					case 5:
						invert = x * y % 2 + x * y % 3 == 0;
						break;
					case 6:
						invert = (x * y % 2 + x * y % 3) % 2 == 0;
						break;
					case 7:
						invert = ((x + y) % 2 + x * y % 3) % 2 == 0;
						break;
					default: throw new Error("Unreachable");
				}
				if (!this.isFunction[y][x] && invert) this.modules[y][x] = !this.modules[y][x];
			}
		}
		getPenaltyScore() {
			let result = 0;
			for (let y = 0; y < this.size; y++) {
				let runColor = false;
				let runX = 0;
				let runHistory = [
					0,
					0,
					0,
					0,
					0,
					0,
					0
				];
				for (let x = 0; x < this.size; x++) if (this.modules[y][x] == runColor) {
					runX++;
					if (runX == 5) result += _QrCode.PENALTY_N1;
					else if (runX > 5) result++;
				} else {
					this.finderPenaltyAddHistory(runX, runHistory);
					if (!runColor) result += this.finderPenaltyCountPatterns(runHistory) * _QrCode.PENALTY_N3;
					runColor = this.modules[y][x];
					runX = 1;
				}
				result += this.finderPenaltyTerminateAndCount(runColor, runX, runHistory) * _QrCode.PENALTY_N3;
			}
			for (let x = 0; x < this.size; x++) {
				let runColor = false;
				let runY = 0;
				let runHistory = [
					0,
					0,
					0,
					0,
					0,
					0,
					0
				];
				for (let y = 0; y < this.size; y++) if (this.modules[y][x] == runColor) {
					runY++;
					if (runY == 5) result += _QrCode.PENALTY_N1;
					else if (runY > 5) result++;
				} else {
					this.finderPenaltyAddHistory(runY, runHistory);
					if (!runColor) result += this.finderPenaltyCountPatterns(runHistory) * _QrCode.PENALTY_N3;
					runColor = this.modules[y][x];
					runY = 1;
				}
				result += this.finderPenaltyTerminateAndCount(runColor, runY, runHistory) * _QrCode.PENALTY_N3;
			}
			for (let y = 0; y < this.size - 1; y++) for (let x = 0; x < this.size - 1; x++) {
				const color = this.modules[y][x];
				if (color == this.modules[y][x + 1] && color == this.modules[y + 1][x] && color == this.modules[y + 1][x + 1]) result += _QrCode.PENALTY_N2;
			}
			let dark = 0;
			for (const row of this.modules) dark = row.reduce((sum, color) => sum + (color ? 1 : 0), dark);
			const total = this.size * this.size;
			const k = Math.ceil(Math.abs(dark * 20 - total * 10) / total) - 1;
			assert(0 <= k && k <= 9);
			result += k * _QrCode.PENALTY_N4;
			assert(0 <= result && result <= 2568888);
			return result;
		}
		getAlignmentPatternPositions() {
			if (this.version == 1) return [];
			else {
				const numAlign = Math.floor(this.version / 7) + 2;
				const step = this.version == 32 ? 26 : Math.ceil((this.version * 4 + 4) / (numAlign * 2 - 2)) * 2;
				let result = [6];
				for (let pos = this.size - 7; result.length < numAlign; pos -= step) result.splice(1, 0, pos);
				return result;
			}
		}
		static getNumRawDataModules(ver) {
			if (ver < _QrCode.MIN_VERSION || ver > _QrCode.MAX_VERSION) throw new RangeError("Version number out of range");
			let result = (16 * ver + 128) * ver + 64;
			if (ver >= 2) {
				const numAlign = Math.floor(ver / 7) + 2;
				result -= (25 * numAlign - 10) * numAlign - 55;
				if (ver >= 7) result -= 36;
			}
			assert(208 <= result && result <= 29648);
			return result;
		}
		static getNumDataCodewords(ver, ecl) {
			return Math.floor(_QrCode.getNumRawDataModules(ver) / 8) - _QrCode.ECC_CODEWORDS_PER_BLOCK[ecl.ordinal][ver] * _QrCode.NUM_ERROR_CORRECTION_BLOCKS[ecl.ordinal][ver];
		}
		static reedSolomonComputeDivisor(degree) {
			if (degree < 1 || degree > 255) throw new RangeError("Degree out of range");
			let result = [];
			for (let i = 0; i < degree - 1; i++) result.push(0);
			result.push(1);
			let root = 1;
			for (let i = 0; i < degree; i++) {
				for (let j = 0; j < result.length; j++) {
					result[j] = _QrCode.reedSolomonMultiply(result[j], root);
					if (j + 1 < result.length) result[j] ^= result[j + 1];
				}
				root = _QrCode.reedSolomonMultiply(root, 2);
			}
			return result;
		}
		static reedSolomonComputeRemainder(data, divisor) {
			let result = divisor.map((_) => 0);
			for (const b of data) {
				const factor = b ^ result.shift();
				result.push(0);
				divisor.forEach((coef, i) => result[i] ^= _QrCode.reedSolomonMultiply(coef, factor));
			}
			return result;
		}
		static reedSolomonMultiply(x, y) {
			if (x >>> 8 != 0 || y >>> 8 != 0) throw new RangeError("Byte out of range");
			let z = 0;
			for (let i = 7; i >= 0; i--) {
				z = z << 1 ^ (z >>> 7) * 285;
				z ^= (y >>> i & 1) * x;
			}
			assert(z >>> 8 == 0);
			return z;
		}
		finderPenaltyCountPatterns(runHistory) {
			const n = runHistory[1];
			assert(n <= this.size * 3);
			const core = n > 0 && runHistory[2] == n && runHistory[3] == n * 3 && runHistory[4] == n && runHistory[5] == n;
			return (core && runHistory[0] >= n * 4 && runHistory[6] >= n ? 1 : 0) + (core && runHistory[6] >= n * 4 && runHistory[0] >= n ? 1 : 0);
		}
		finderPenaltyTerminateAndCount(currentRunColor, currentRunLength, runHistory) {
			if (currentRunColor) {
				this.finderPenaltyAddHistory(currentRunLength, runHistory);
				currentRunLength = 0;
			}
			currentRunLength += this.size;
			this.finderPenaltyAddHistory(currentRunLength, runHistory);
			return this.finderPenaltyCountPatterns(runHistory);
		}
		finderPenaltyAddHistory(currentRunLength, runHistory) {
			if (runHistory[0] == 0) currentRunLength += this.size;
			runHistory.pop();
			runHistory.unshift(currentRunLength);
		}
	};
	_QrCode.MIN_VERSION = 1;
	_QrCode.MAX_VERSION = 40;
	_QrCode.PENALTY_N1 = 3;
	_QrCode.PENALTY_N2 = 3;
	_QrCode.PENALTY_N3 = 40;
	_QrCode.PENALTY_N4 = 10;
	_QrCode.ECC_CODEWORDS_PER_BLOCK = [
		[
			-1,
			7,
			10,
			15,
			20,
			26,
			18,
			20,
			24,
			30,
			18,
			20,
			24,
			26,
			30,
			22,
			24,
			28,
			30,
			28,
			28,
			28,
			28,
			30,
			30,
			26,
			28,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30
		],
		[
			-1,
			10,
			16,
			26,
			18,
			24,
			16,
			18,
			22,
			22,
			26,
			30,
			22,
			22,
			24,
			24,
			28,
			28,
			26,
			26,
			26,
			26,
			28,
			28,
			28,
			28,
			28,
			28,
			28,
			28,
			28,
			28,
			28,
			28,
			28,
			28,
			28,
			28,
			28,
			28,
			28
		],
		[
			-1,
			13,
			22,
			18,
			26,
			18,
			24,
			18,
			22,
			20,
			24,
			28,
			26,
			24,
			20,
			30,
			24,
			28,
			28,
			26,
			30,
			28,
			30,
			30,
			30,
			30,
			28,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30
		],
		[
			-1,
			17,
			28,
			22,
			16,
			22,
			28,
			26,
			26,
			24,
			28,
			24,
			28,
			22,
			24,
			24,
			30,
			28,
			28,
			26,
			28,
			30,
			24,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30,
			30
		]
	];
	_QrCode.NUM_ERROR_CORRECTION_BLOCKS = [
		[
			-1,
			1,
			1,
			1,
			1,
			1,
			2,
			2,
			2,
			2,
			4,
			4,
			4,
			4,
			4,
			6,
			6,
			6,
			6,
			7,
			8,
			8,
			9,
			9,
			10,
			12,
			12,
			12,
			13,
			14,
			15,
			16,
			17,
			18,
			19,
			19,
			20,
			21,
			22,
			24,
			25
		],
		[
			-1,
			1,
			1,
			1,
			2,
			2,
			4,
			4,
			4,
			5,
			5,
			5,
			8,
			9,
			9,
			10,
			10,
			11,
			13,
			14,
			16,
			17,
			17,
			18,
			20,
			21,
			23,
			25,
			26,
			28,
			29,
			31,
			33,
			35,
			37,
			38,
			40,
			43,
			45,
			47,
			49
		],
		[
			-1,
			1,
			1,
			2,
			2,
			4,
			4,
			6,
			6,
			8,
			8,
			8,
			10,
			12,
			16,
			12,
			17,
			16,
			18,
			21,
			20,
			23,
			23,
			25,
			27,
			29,
			34,
			34,
			35,
			38,
			40,
			43,
			45,
			48,
			51,
			53,
			56,
			59,
			62,
			65,
			68
		],
		[
			-1,
			1,
			1,
			2,
			4,
			4,
			4,
			5,
			6,
			8,
			8,
			11,
			11,
			16,
			16,
			18,
			16,
			19,
			21,
			25,
			25,
			25,
			34,
			30,
			32,
			35,
			37,
			40,
			42,
			45,
			48,
			51,
			54,
			57,
			60,
			63,
			66,
			70,
			74,
			77,
			81
		]
	];
	qrcodegen2.QrCode = _QrCode;
	function appendBits(val, len, bb) {
		if (len < 0 || len > 31 || val >>> len != 0) throw new RangeError("Value out of range");
		for (let i = len - 1; i >= 0; i--) bb.push(val >>> i & 1);
	}
	function getBit(x, i) {
		return (x >>> i & 1) != 0;
	}
	function assert(cond) {
		if (!cond) throw new Error("Assertion error");
	}
	const _QrSegment = class _QrSegment {
		constructor(mode, numChars, bitData) {
			this.mode = mode;
			this.numChars = numChars;
			this.bitData = bitData;
			if (numChars < 0) throw new RangeError("Invalid argument");
			this.bitData = bitData.slice();
		}
		static makeBytes(data) {
			let bb = [];
			for (const b of data) appendBits(b, 8, bb);
			return new _QrSegment(_QrSegment.Mode.BYTE, data.length, bb);
		}
		static makeNumeric(digits) {
			if (!_QrSegment.isNumeric(digits)) throw new RangeError("String contains non-numeric characters");
			let bb = [];
			for (let i = 0; i < digits.length;) {
				const n = Math.min(digits.length - i, 3);
				appendBits(parseInt(digits.substring(i, i + n), 10), n * 3 + 1, bb);
				i += n;
			}
			return new _QrSegment(_QrSegment.Mode.NUMERIC, digits.length, bb);
		}
		static makeAlphanumeric(text) {
			if (!_QrSegment.isAlphanumeric(text)) throw new RangeError("String contains unencodable characters in alphanumeric mode");
			let bb = [];
			let i = 0;
			for (; i + 2 <= text.length; i += 2) {
				let temp = _QrSegment.ALPHANUMERIC_CHARSET.indexOf(text.charAt(i)) * 45;
				temp += _QrSegment.ALPHANUMERIC_CHARSET.indexOf(text.charAt(i + 1));
				appendBits(temp, 11, bb);
			}
			if (i < text.length) appendBits(_QrSegment.ALPHANUMERIC_CHARSET.indexOf(text.charAt(i)), 6, bb);
			return new _QrSegment(_QrSegment.Mode.ALPHANUMERIC, text.length, bb);
		}
		static makeSegments(text) {
			if (text == "") return [];
			else if (_QrSegment.isNumeric(text)) return [_QrSegment.makeNumeric(text)];
			else if (_QrSegment.isAlphanumeric(text)) return [_QrSegment.makeAlphanumeric(text)];
			else return [_QrSegment.makeBytes(_QrSegment.toUtf8ByteArray(text))];
		}
		static makeEci(assignVal) {
			let bb = [];
			if (assignVal < 0) throw new RangeError("ECI assignment value out of range");
			else if (assignVal < 128) appendBits(assignVal, 8, bb);
			else if (assignVal < 16384) {
				appendBits(2, 2, bb);
				appendBits(assignVal, 14, bb);
			} else if (assignVal < 1e6) {
				appendBits(6, 3, bb);
				appendBits(assignVal, 21, bb);
			} else throw new RangeError("ECI assignment value out of range");
			return new _QrSegment(_QrSegment.Mode.ECI, 0, bb);
		}
		static isNumeric(text) {
			return _QrSegment.NUMERIC_REGEX.test(text);
		}
		static isAlphanumeric(text) {
			return _QrSegment.ALPHANUMERIC_REGEX.test(text);
		}
		getData() {
			return this.bitData.slice();
		}
		static getTotalBits(segs, version) {
			let result = 0;
			for (const seg of segs) {
				const ccbits = seg.mode.numCharCountBits(version);
				if (seg.numChars >= 1 << ccbits) return 1e400;
				result += 4 + ccbits + seg.bitData.length;
			}
			return result;
		}
		static toUtf8ByteArray(str) {
			str = encodeURI(str);
			let result = [];
			for (let i = 0; i < str.length; i++) if (str.charAt(i) != "%") result.push(str.charCodeAt(i));
			else {
				result.push(parseInt(str.substring(i + 1, i + 3), 16));
				i += 2;
			}
			return result;
		}
	};
	_QrSegment.NUMERIC_REGEX = /^[0-9]*$/;
	_QrSegment.ALPHANUMERIC_REGEX = /^[A-Z0-9 $%*+.\/:-]*$/;
	_QrSegment.ALPHANUMERIC_CHARSET = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
	let QrSegment = _QrSegment;
	qrcodegen2.QrSegment = _QrSegment;
})(qrcodegen || (qrcodegen = {}));
((qrcodegen2) => {
	((QrCode2) => {
		const _Ecc = class _Ecc {
			constructor(ordinal, formatBits) {
				this.ordinal = ordinal;
				this.formatBits = formatBits;
			}
		};
		_Ecc.LOW = new _Ecc(0, 1);
		_Ecc.MEDIUM = new _Ecc(1, 0);
		_Ecc.QUARTILE = new _Ecc(2, 3);
		_Ecc.HIGH = new _Ecc(3, 2);
		QrCode2.Ecc = _Ecc;
	})(qrcodegen2.QrCode || (qrcodegen2.QrCode = {}));
})(qrcodegen || (qrcodegen = {}));
((qrcodegen2) => {
	((QrSegment2) => {
		const _Mode = class _Mode {
			constructor(modeBits, numBitsCharCount) {
				this.modeBits = modeBits;
				this.numBitsCharCount = numBitsCharCount;
			}
			numCharCountBits(ver) {
				return this.numBitsCharCount[Math.floor((ver + 7) / 17)];
			}
		};
		_Mode.NUMERIC = new _Mode(1, [
			10,
			12,
			14
		]);
		_Mode.ALPHANUMERIC = new _Mode(2, [
			9,
			11,
			13
		]);
		_Mode.BYTE = new _Mode(4, [
			8,
			16,
			16
		]);
		_Mode.KANJI = new _Mode(8, [
			8,
			10,
			12
		]);
		_Mode.ECI = new _Mode(7, [
			0,
			0,
			0
		]);
		QrSegment2.Mode = _Mode;
	})(qrcodegen2.QrSegment || (qrcodegen2.QrSegment = {}));
})(qrcodegen || (qrcodegen = {}));
var qrcodegen_default = qrcodegen;
/**
* @license qrcode.react
* Copyright (c) Paul O'Shannessy
* SPDX-License-Identifier: ISC
*/
var ERROR_LEVEL_MAP = {
	L: qrcodegen_default.QrCode.Ecc.LOW,
	M: qrcodegen_default.QrCode.Ecc.MEDIUM,
	Q: qrcodegen_default.QrCode.Ecc.QUARTILE,
	H: qrcodegen_default.QrCode.Ecc.HIGH
};
var DEFAULT_SIZE = 128;
var DEFAULT_LEVEL = "L";
var DEFAULT_BGCOLOR = "#FFFFFF";
var DEFAULT_FGCOLOR = "#000000";
var DEFAULT_INCLUDEMARGIN = false;
var DEFAULT_MINVERSION = 1;
var SPEC_MARGIN_SIZE = 4;
var DEFAULT_MARGIN_SIZE = 0;
var DEFAULT_IMG_SCALE = .1;
function generatePath(modules, margin = 0) {
	const ops = [];
	modules.forEach(function(row, y) {
		let start = null;
		row.forEach(function(cell, x) {
			if (!cell && start !== null) {
				ops.push(`M${start + margin} ${y + margin}h${x - start}v1H${start + margin}z`);
				start = null;
				return;
			}
			if (x === row.length - 1) {
				if (!cell) return;
				if (start === null) ops.push(`M${x + margin},${y + margin} h1v1H${x + margin}z`);
				else ops.push(`M${start + margin},${y + margin} h${x + 1 - start}v1H${start + margin}z`);
				return;
			}
			if (cell && start === null) start = x;
		});
	});
	return ops.join("");
}
function excavateModules(modules, excavation) {
	return modules.slice().map((row, y) => {
		if (y < excavation.y || y >= excavation.y + excavation.h) return row;
		return row.map((cell, x) => {
			if (x < excavation.x || x >= excavation.x + excavation.w) return cell;
			return false;
		});
	});
}
function getImageSettings(cells, size, margin, imageSettings) {
	if (imageSettings == null) return null;
	const numCells = cells.length + margin * 2;
	const defaultSize = Math.floor(size * DEFAULT_IMG_SCALE);
	const scale = numCells / size;
	const w = (imageSettings.width || defaultSize) * scale;
	const h = (imageSettings.height || defaultSize) * scale;
	const x = imageSettings.x == null ? cells.length / 2 - w / 2 : imageSettings.x * scale;
	const y = imageSettings.y == null ? cells.length / 2 - h / 2 : imageSettings.y * scale;
	const opacity = imageSettings.opacity == null ? 1 : imageSettings.opacity;
	let excavation = null;
	if (imageSettings.excavate) {
		let floorX = Math.floor(x);
		let floorY = Math.floor(y);
		excavation = {
			x: floorX,
			y: floorY,
			w: Math.ceil(w + x - floorX),
			h: Math.ceil(h + y - floorY)
		};
	}
	const crossOrigin = imageSettings.crossOrigin;
	return {
		x,
		y,
		h,
		w,
		excavation,
		opacity,
		crossOrigin
	};
}
function getMarginSize(includeMargin, marginSize) {
	if (marginSize != null) return Math.max(Math.floor(marginSize), 0);
	return includeMargin ? SPEC_MARGIN_SIZE : DEFAULT_MARGIN_SIZE;
}
function useQRCode({ value, level, minVersion, includeMargin, marginSize, imageSettings, size, boostLevel }) {
	let qrcode = import_react.useMemo(() => {
		const segments = (Array.isArray(value) ? value : [value]).reduce((accum, v) => {
			accum.push(...qrcodegen_default.QrSegment.makeSegments(v));
			return accum;
		}, []);
		return qrcodegen_default.QrCode.encodeSegments(segments, ERROR_LEVEL_MAP[level], minVersion, void 0, void 0, boostLevel);
	}, [
		value,
		level,
		minVersion,
		boostLevel
	]);
	const { cells, margin, numCells, calculatedImageSettings } = import_react.useMemo(() => {
		let cells2 = qrcode.getModules();
		const margin2 = getMarginSize(includeMargin, marginSize);
		return {
			cells: cells2,
			margin: margin2,
			numCells: cells2.length + margin2 * 2,
			calculatedImageSettings: getImageSettings(cells2, size, margin2, imageSettings)
		};
	}, [
		qrcode,
		size,
		imageSettings,
		includeMargin,
		marginSize
	]);
	return {
		qrcode,
		margin,
		cells,
		numCells,
		calculatedImageSettings
	};
}
var SUPPORTS_PATH2D = function() {
	try {
		new Path2D().addPath(new Path2D());
	} catch (e) {
		return false;
	}
	return true;
}();
var QRCodeCanvas = import_react.forwardRef(function QRCodeCanvas2(props, forwardedRef) {
	const _a = props, { value, size = DEFAULT_SIZE, level = DEFAULT_LEVEL, bgColor = DEFAULT_BGCOLOR, fgColor = DEFAULT_FGCOLOR, includeMargin = DEFAULT_INCLUDEMARGIN, minVersion = DEFAULT_MINVERSION, boostLevel, marginSize, imageSettings } = _a;
	const _b = __objRest(_a, [
		"value",
		"size",
		"level",
		"bgColor",
		"fgColor",
		"includeMargin",
		"minVersion",
		"boostLevel",
		"marginSize",
		"imageSettings"
	]), { style } = _b, otherProps = __objRest(_b, ["style"]);
	const imgSrc = imageSettings == null ? void 0 : imageSettings.src;
	const _canvas = import_react.useRef(null);
	const _image = import_react.useRef(null);
	const setCanvasRef = import_react.useCallback((node) => {
		_canvas.current = node;
		if (typeof forwardedRef === "function") forwardedRef(node);
		else if (forwardedRef) forwardedRef.current = node;
	}, [forwardedRef]);
	const [isImgLoaded, setIsImageLoaded] = import_react.useState(false);
	const { margin, cells, numCells, calculatedImageSettings } = useQRCode({
		value,
		level,
		minVersion,
		boostLevel,
		includeMargin,
		marginSize,
		imageSettings,
		size
	});
	import_react.useEffect(() => {
		if (_canvas.current != null) {
			const canvas = _canvas.current;
			const ctx = canvas.getContext("2d");
			if (!ctx) return;
			let cellsToDraw = cells;
			const image = _image.current;
			const haveImageToRender = calculatedImageSettings != null && image !== null && image.complete && image.naturalHeight !== 0 && image.naturalWidth !== 0;
			if (haveImageToRender) {
				if (calculatedImageSettings.excavation != null) cellsToDraw = excavateModules(cells, calculatedImageSettings.excavation);
			}
			const pixelRatio = window.devicePixelRatio || 1;
			canvas.height = canvas.width = size * pixelRatio;
			const scale = size / numCells * pixelRatio;
			ctx.scale(scale, scale);
			ctx.fillStyle = bgColor;
			ctx.fillRect(0, 0, numCells, numCells);
			ctx.fillStyle = fgColor;
			if (SUPPORTS_PATH2D) ctx.fill(new Path2D(generatePath(cellsToDraw, margin)));
			else cells.forEach(function(row, rdx) {
				row.forEach(function(cell, cdx) {
					if (cell) ctx.fillRect(cdx + margin, rdx + margin, 1, 1);
				});
			});
			if (calculatedImageSettings) ctx.globalAlpha = calculatedImageSettings.opacity;
			if (haveImageToRender) ctx.drawImage(image, calculatedImageSettings.x + margin, calculatedImageSettings.y + margin, calculatedImageSettings.w, calculatedImageSettings.h);
		}
	});
	import_react.useEffect(() => {
		setIsImageLoaded(false);
	}, [imgSrc]);
	const canvasStyle = __spreadValues({
		height: size,
		width: size
	}, style);
	let img = null;
	if (imgSrc != null) img = /* @__PURE__ */ import_react.createElement("img", {
		src: imgSrc,
		key: imgSrc,
		style: { display: "none" },
		onLoad: () => {
			setIsImageLoaded(true);
		},
		ref: _image,
		crossOrigin: calculatedImageSettings == null ? void 0 : calculatedImageSettings.crossOrigin
	});
	return /* @__PURE__ */ import_react.createElement(import_react.Fragment, null, /* @__PURE__ */ import_react.createElement("canvas", __spreadValues({
		style: canvasStyle,
		height: size,
		width: size,
		ref: setCanvasRef,
		role: "img"
	}, otherProps)), img);
});
QRCodeCanvas.displayName = "QRCodeCanvas";
var QRCodeSVG = import_react.forwardRef(function QRCodeSVG2(props, forwardedRef) {
	const _a = props, { value, size = DEFAULT_SIZE, level = DEFAULT_LEVEL, bgColor = DEFAULT_BGCOLOR, fgColor = DEFAULT_FGCOLOR, includeMargin = DEFAULT_INCLUDEMARGIN, minVersion = DEFAULT_MINVERSION, boostLevel, title, marginSize, imageSettings } = _a, otherProps = __objRest(_a, [
		"value",
		"size",
		"level",
		"bgColor",
		"fgColor",
		"includeMargin",
		"minVersion",
		"boostLevel",
		"title",
		"marginSize",
		"imageSettings"
	]);
	const { margin, cells, numCells, calculatedImageSettings } = useQRCode({
		value,
		level,
		minVersion,
		boostLevel,
		includeMargin,
		marginSize,
		imageSettings,
		size
	});
	let cellsToDraw = cells;
	let image = null;
	if (imageSettings != null && calculatedImageSettings != null) {
		if (calculatedImageSettings.excavation != null) cellsToDraw = excavateModules(cells, calculatedImageSettings.excavation);
		image = /* @__PURE__ */ import_react.createElement("image", {
			href: imageSettings.src,
			height: calculatedImageSettings.h,
			width: calculatedImageSettings.w,
			x: calculatedImageSettings.x + margin,
			y: calculatedImageSettings.y + margin,
			preserveAspectRatio: "none",
			opacity: calculatedImageSettings.opacity,
			crossOrigin: calculatedImageSettings.crossOrigin
		});
	}
	const fgPath = generatePath(cellsToDraw, margin);
	return /* @__PURE__ */ import_react.createElement("svg", __spreadValues({
		height: size,
		width: size,
		viewBox: `0 0 ${numCells} ${numCells}`,
		ref: forwardedRef,
		role: "img"
	}, otherProps), !!title && /* @__PURE__ */ import_react.createElement("title", null, title), /* @__PURE__ */ import_react.createElement("path", {
		fill: bgColor,
		d: `M0,0 h${numCells}v${numCells}H0z`,
		shapeRendering: "crispEdges"
	}), /* @__PURE__ */ import_react.createElement("path", {
		fill: fgColor,
		d: fgPath,
		shapeRendering: "crispEdges"
	}), image);
});
QRCodeSVG.displayName = "QRCodeSVG";
// src/components/PhoneSetup.tsx
function PhoneSetup() {
	const modal = (0, import_react.useRef)(null);
	const [address, setAddress] = (0, import_react.useState)("");
	const [copied, setCopied] = (0, import_react.useState)(false);
	const [embedded, setEmbedded] = (0, import_react.useState)(false);
	(0, import_react.useEffect)(() => setEmbedded(desktop()), []);
	if (embedded) return null;
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
		className: "h-9 cursor-pointer whitespace-nowrap font-medium hover:text-ink",
		type: "button",
		onClick: () => {
			setAddress(location.origin);
			setCopied(false);
			modal.current?.showModal();
		},
		children: "Connect phone"
	}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("dialog", {
		ref: modal,
		"aria-labelledby": "phone-title",
		className: "m-auto w-[calc(100%-2rem)] max-w-sm rounded-xl bg-ground p-6 text-left text-ink shadow-xl backdrop:bg-black/40",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex items-center justify-between gap-2",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
					id: "phone-title",
					className: "text-base font-semibold",
					children: "Connect your phone"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("form", {
					method: "dialog",
					children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
						className: "cursor-pointer px-1 text-sm text-ink-soft",
						children: "Close"
					})
				})]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
				className: "mt-2 text-sm text-ink-soft",
				children: [
					"Open Yaklet on your phone, choose ",
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", { children: "Scan QR code" }),
					", then confirm the address and sign in."
				]
			}),
			address && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(QRCodeSVG, {
				title: "Yaklet server address",
				value: address,
				size: 200,
				level: "M",
				marginSize: 4,
				className: "mx-auto my-4 rounded-lg"
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex items-center justify-between gap-3 rounded-lg bg-paper px-3 py-2 text-sm",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					className: "break-all font-medium select-all",
					children: address
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
					className: "cursor-pointer font-medium text-ink-soft hover:text-ink",
					onClick: async () => {
						try {
							await navigator.clipboard.writeText(address);
							setCopied(true);
						} catch {
							const label = modal.current?.querySelector("span");
							if (label) window.getSelection()?.selectAllChildren(label);
						}
					},
					children: copied ? "Copied" : "Copy"
				})]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "mt-3 text-xs text-ink-soft",
				children: address.startsWith("http:") ? "Local development only. A physical phone needs the deployed HTTPS address." : "The QR code only contains the server address. Your account stays private."
			})
		]
	})] });
}
// src/components/Appearance.tsx
var themes = {
	system: "System",
	light: "Light",
	dark: "Dark",
	tokyo: "Tokyo Night"
};
var key = "yaklet.appearance";
function resolveTheme(value, dark) {
	if (value === "light" || value === "dark" || value === "tokyo") return value;
	return dark ? "dark" : "light";
}
function Appearance() {
	const [choice, choose] = (0, import_react.useState)("system");
	(0, import_react.useEffect)(() => {
		const read = () => {
			try {
				const v = mobileAppearance(navigator.userAgent) ?? localStorage.getItem(key);
				choose(v && Object.hasOwn(themes, v) ? v : "system");
			} catch {}
		};
		document.documentElement.toggleAttribute("data-native", desktop());
		read();
		window.addEventListener("storage", read);
		return () => window.removeEventListener("storage", read);
	}, []);
	(0, import_react.useEffect)(() => {
		const mq = matchMedia("(prefers-color-scheme: dark)");
		const paint = () => {
			const mode = resolveTheme(choice, mq.matches);
			document.documentElement.dataset.appearance = mode;
			document.querySelector("meta[name=\"theme-color\"]")?.setAttribute("content", {
				tokyo: "#16161e",
				dark: "#18191c",
				light: "#fafafa"
			}[mode]);
		};
		paint();
		mq.addEventListener("change", paint);
		return () => {
			mq.removeEventListener("change", paint);
			delete document.documentElement.dataset.appearance;
		};
	}, [choice]);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
		className: "relative flex h-8 w-8 shrink-0 items-center justify-center rounded-md hover:bg-line",
		title: "Appearance · " + themes[choice],
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("svg", {
			width: "16",
			height: "16",
			viewBox: "0 0 16 16",
			fill: "none",
			stroke: "currentColor",
			"aria-hidden": true,
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("circle", {
				cx: "8",
				cy: "8",
				r: "6"
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("path", {
				d: "M8 2a6 6 0 010 12Z",
				fill: "currentColor"
			})]
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("select", {
			"aria-label": "Appearance",
			className: "absolute inset-0 w-full cursor-pointer opacity-0",
			value: choice,
			onChange: (e) => {
				choose(e.target.value);
				try {
					localStorage.setItem(key, e.target.value);
				} catch {}
			},
			children: Object.entries(themes).map(([id, label]) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
				value: id,
				children: label
			}, id))
		})]
	});
}
// src/components/Logo.tsx
/**
* The yaklet mark: a speech bubble with a yak's horns and someone typing.
* Same shapes as the app icon (crates/app/assets/icon.svg), cropped to the mark.
*/
function Logo({ height = 22, color = "#1f5fbf", dots = "#ffffff" }) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("svg", {
		height,
		width: height * 704 / 586,
		viewBox: "160 236 704 586",
		"aria-hidden": "true",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("g", {
			fill: color,
			stroke: color,
			strokeLinejoin: "round",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("path", {
					d: "M330 470 C 222 462 168 384 204 246 C 222 330 272 378 404 394 Z",
					strokeWidth: "8"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("path", {
					d: "M694 470 C 802 462 856 384 820 246 C 802 330 752 378 620 394 Z",
					strokeWidth: "8"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("rect", {
					x: "252",
					y: "380",
					width: "520",
					height: "360",
					rx: "150",
					stroke: "none"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("path", {
					d: "M340 690 L 300 812 L 450 718 Z",
					strokeWidth: "12"
				})
			]
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("g", {
			fill: dots,
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("circle", {
					cx: "414",
					cy: "560",
					r: "34"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("circle", {
					cx: "512",
					cy: "560",
					r: "34"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("circle", {
					cx: "610",
					cy: "560",
					r: "34"
				})
			]
		})]
	});
}
// src/styles.css?url
var styles_default = "/assets/styles-Dq0mGNwy.css";
// src/routes/__root.tsx
var BAR = "#1f5fbf";
var Route$9 = createRootRoute({
	beforeLoad: async () => ({ me: await getMe() }),
	head: () => ({
		meta: [
			{ charSet: "utf-8" },
			{
				name: "viewport",
				content: "width=device-width, initial-scale=1, viewport-fit=cover, interactive-widget=resizes-content"
			},
			{
				name: "theme-color",
				content: BAR
			},
			{
				name: "color-scheme",
				content: "light"
			},
			{ title: "yaklet · chat for your team" },
			{
				name: "description",
				content: "Simple team chat for small businesses. Open source and free to host yourself, or hosted for a flat monthly price."
			}
		],
		links: [
			{
				rel: "stylesheet",
				href: styles_default
			},
			{
				rel: "icon",
				type: "image/svg+xml",
				href: "/favicon.svg"
			},
			{
				rel: "manifest",
				href: "/app.webmanifest"
			},
			{
				rel: "apple-touch-icon",
				href: "/apple-touch-icon.png"
			}
		]
	}),
	shellComponent: Shell,
	notFoundComponent: NotFound
});
function Shell({ children }) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("html", {
		lang: "en",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("head", { children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(HeadContent, {}) }), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("body", { children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(TopBar, {}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("main", { children }),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Scripts, {})
		] })]
	});
}
function TopBar() {
	const { me } = Route$9.useRouteContext();
	const router = useRouter();
	const { pathname } = useLocation();
	const home = !me && pathname === "/";
	const workspaceId = /^\/w\/([^/]+)/.exec(pathname)?.[1];
	const workspace = me?.workspaces.find((w) => w.id === workspaceId);
	const chat = /^\/w\/[^/]+\/?$/.test(pathname);
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	async function leave() {
		setBusy(true);
		setProblem("");
		try {
			await signOut();
			if (typeof caches !== "undefined") await caches.delete("yaklet-alerts").catch(() => {});
			forgetDrafts();
			forgetChats();
			await router.invalidate();
			await router.navigate({ to: "/signin" });
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	if (workspace && me) return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("header", {
		"data-web-bar": true,
		className: "bg-ground pt-[env(safe-area-inset-top)] pr-[env(safe-area-inset-right)] pl-[env(safe-area-inset-left)] text-[13px] text-ink-soft shadow-[inset_0_-1px_var(--color-line)]",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "flex h-9 items-center gap-2 px-4",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Link, {
					to: "/",
					className: "inline-flex h-full shrink-0 items-center gap-1.5 font-bold text-ink",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Logo, {
						height: 16,
						color: "currentColor",
						dots: "var(--color-paper)"
					}), "yaklet"]
				}),
				false,
				!chat && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					"aria-hidden": true,
					className: "text-field",
					children: "/"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Link, {
					to: "/w/$workspaceId",
					params: { workspaceId: workspace.id },
					className: "min-w-0 truncate font-medium hover:text-ink",
					title: workspace.name + " chat",
					children: [workspace.name, " chat"]
				})] }),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "ml-auto flex min-w-0 items-center gap-2 text-xs max-sm:shrink-0",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "hidden truncate sm:block",
							title: me.user.email,
							children: me.user.email
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PhoneSetup, {}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Appearance, {}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
							type: "button",
							onClick: leave,
							disabled: busy,
							className: "h-9 shrink-0 cursor-pointer font-medium hover:text-ink disabled:opacity-60",
							children: busy ? "One sec…" : "Sign out"
						})
					]
				})
			]
		}), problem && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			role: "alert",
			className: "bg-coral-wash px-4 py-2 text-center text-sm text-coral",
			children: problem
		})]
	});
	const bar = BAR;
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("header", {
		className: "pt-[env(safe-area-inset-top)] pr-[env(safe-area-inset-right)] pl-[env(safe-area-inset-left)] text-white",
		style: { backgroundColor: bar },
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: `mx-auto flex h-11 w-full items-center justify-between px-4 ${home ? "max-w-4xl" : "max-w-xl"}`,
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Link, {
					to: "/",
					className: "flex items-center gap-1.5 text-white no-underline",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Logo, {
						height: 20,
						color: "#ffffff",
						dots: bar
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "text-[17px] font-bold",
						children: "yaklet"
					})]
				}),
				home && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("nav", {
					className: "flex items-center gap-5 text-[13px] font-medium",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("a", {
							href: "#pricing",
							className: "hidden text-white no-underline hover:underline sm:inline",
							children: "Pricing"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("a", {
							href: "#questions",
							className: "hidden text-white no-underline hover:underline sm:inline",
							children: "Questions"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Link, {
							to: "/signin",
							className: "flex min-h-11 items-center text-white no-underline hover:underline",
							children: "Sign in"
						})
					]
				}),
				me && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "flex items-center gap-4 text-[13px]",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "hidden text-white/80 sm:inline",
						children: me.user.email
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
						type: "button",
						onClick: leave,
						disabled: busy,
						className: "min-h-11 cursor-pointer font-medium text-white underline-offset-4 hover:underline disabled:cursor-not-allowed disabled:opacity-60",
						children: busy ? "One sec…" : "Sign out"
					})]
				})
			]
		}), problem && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			role: "alert",
			className: "bg-coral-wash px-4 py-2 text-center text-sm font-medium text-coral",
			children: problem
		})]
	});
}
function NotFound() {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Page, { children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "pt-10 text-center",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
				className: "text-3xl font-bold",
				children: "This page wandered off"
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "mt-2 text-ink-soft",
				children: "It may have moved, or you may not have access to it."
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Link, {
				to: "/",
				className: "mt-6 inline-block font-semibold text-blue",
				children: "Back to your workspaces"
			})
		]
	}) });
}
// src/routes/index.tsx
var $$splitComponentImporter$8 = () => import("./routes-DZFJgmDj.js");
var Route$8 = createFileRoute("/")({
	loader: async ({ context }) => {
		const info = await getServerInfo();
		if (!context.me && !info.hosted) throw redirect({ to: "/signin" });
		return info;
	},
	component: lazyRouteComponent($$splitComponentImporter$8, "component")
});
// src/routes/signin.tsx
var $$splitComponentImporter$7 = () => import("./signin-CAAXVpjq.js");
/** A sign-in link's or setup link's token: plain, so a made-up link can't
* put other words on the page or in a request. */
function looksLikeToken(value) {
	return typeof value === "string" && /^[A-Za-z0-9_.~-]{1,200}$/.test(value);
}
function looksLikeEmail(value) {
	return typeof value === "string" && value.length <= 254 && /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value);
}
var Route$7 = createFileRoute("/signin")({
	validateSearch: (search) => ({
		returnTo: safeReturn(search.returnTo) === "/" ? void 0 : safeReturn(search.returnTo),
		email: looksLikeEmail(search.email) ? search.email : void 0,
		link: looksLikeToken(search.link) ? search.link : void 0,
		setup: looksLikeToken(search.setup) ? search.setup : void 0
	}),
	beforeLoad: ({ context, search }) => {
		if (!context.me) return;
		if (search.link || search.setup) return;
		const invited = search.email?.toLowerCase();
		if (!invited || invited === context.me.user.email.toLowerCase()) throw redirect({ to: "/" });
	},
	loader: () => getServerInfo(),
	component: lazyRouteComponent($$splitComponentImporter$7, "component")
});
/** A sign-in link opened: says whose account it is, and signs in only
* when asked, so a link sent to trick someone into another's account, or
* opened by a mail scanner, does nothing. */
/** The server's setup link: its first owner signs in, as an address of
* theirs, to make its workspace. */
/** Signs in with a sign-in link pasted here. */
// src/routes/w.$workspaceId.tsx
var $$splitComponentImporter$6 = () => import("./w._workspaceId-sWFD9-Ay.js");
var Route$6 = createFileRoute("/w/$workspaceId")({
	beforeLoad: ({ context, params, location }) => {
		const target = readTarget(new URLSearchParams(location.searchStr).get("at"));
		if (!context.me) throw redirect({
			to: "/signin",
			search: { returnTo: target ? messagePath(params.workspaceId, target) : void 0 }
		});
		const workspace = context.me.workspaces.find((candidate) => candidate.id === params.workspaceId);
		if (!workspace) throw notFound();
		return {
			me: context.me,
			workspace
		};
	},
	component: lazyRouteComponent($$splitComponentImporter$6, "component"),
	head: () => ({ meta: [{
		name: "theme-color",
		content: "#fafafa"
	}] })
});
// src/routes/w.$workspaceId.index.tsx
var $$splitComponentImporter$5 = () => import("./w._workspaceId.index-Bznj-2bB.js").then((n) => n.t);
var Route$5 = createFileRoute("/w/$workspaceId/")({
	ssr: false,
	head: ({ match }) => ({ meta: [{ title: `${match.context.workspace.name} · yaklet` }] }),
	component: lazyRouteComponent($$splitComponentImporter$5, "component"),
	pendingComponent: () => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
		className: "p-8 text-center text-ink-soft",
		children: "Opening the chat…"
	})
});
// src/routes/w.$workspaceId.integrations.tsx
var $$splitComponentImporter$4 = () => import("./w._workspaceId.integrations-uEWXaa9X.js");
var IDS = [
	"apps",
	"tinyfish",
	"provided-models",
	"openrouter",
	"vercel",
	"cloudflare-ai",
	"cloudflare",
	"other-keys"
];
/** Whether the workspace's agents are on: off, what they use is out of
* sight. */
/** Whether an integration is for agents: all but Cloudflare's sites and
* apps. */
var Route$4 = createFileRoute("/w/$workspaceId/integrations")({
	head: () => ({ meta: [{ title: "Integrations · yaklet" }] }),
	validateSearch: (search) => typeof search.open === "string" && IDS.includes(search.open) ? { open: search.open } : {},
	loader: async ({ params, context }) => {
		if (context.workspace.guest) return null;
		const data = await getIntegrations({ data: { workspaceId: params.workspaceId } });
		if (!data) throw notFound();
		return data;
	},
	component: lazyRouteComponent($$splitComponentImporter$4, "component")
});
/** Numbered steps, each with a link to where it's done. */
/** Runs a change, saying what went wrong, then shows what's true now. */
/** The monthly limit, as typed: a number, nothing, or what's wrong. */
/** What's deployed in the company's Cloudflare account, with its addresses. */
/** This site's address, once the page is in a browser: where apps call. */
/** Something shown this once, such as a token, to copy now. */
/**
* Apps and webhooks: each app a bot member with a token for the API, and
* webhooks that post to a channel. Owners and admins add and change them;
* everyone else sees what's here.
*/
/** Removing a set-up integration, asked first. */
/**
* Other keys: secrets the workspace's agents use, by the names their tools
* look for. Everyone sees what's here, never a value; owners and admins
* add, replace and remove them.
*/
// src/routes/w.$workspaceId.knowledge.tsx
var $$splitComponentImporter$3 = () => import("./w._workspaceId.knowledge-BOwLdY2h.js");
var Route$3 = createFileRoute("/w/$workspaceId/knowledge")({
	ssr: false,
	validateSearch: (raw) => ({
		collection: typeof raw.collection === "string" ? raw.collection : void 0,
		doc: typeof raw.doc === "string" ? raw.doc : void 0,
		version: typeof raw.version === "number" ? raw.version : void 0
	}),
	head: () => ({ meta: [{ title: "Knowledge · yaklet" }] }),
	component: lazyRouteComponent($$splitComponentImporter$3, "component")
});
// src/routes/w.$workspaceId.settings.tsx
var $$splitComponentImporter$2 = () => import("./w._workspaceId.settings-DhuNCvWz.js");
/** "guest" or "single-channel guest", with when their access ends. */
/** A channel's mark before its name: # for public, a lock for private. */
/** How long a guest's access lasts, in days, if it ends. */
/**
* Whether `mine` may remove someone with `theirs`: owners anyone else but
* owners, whom only the primary owner removes; admins only members.
*/
var Route$2 = createFileRoute("/w/$workspaceId/settings")({
	head: () => ({ meta: [{ title: "Settings · yaklet" }] }),
	loader: async ({ params, context }) => {
		if (context.workspace.guest) return {
			members: [],
			invites: [],
			channels: [],
			ai: null,
			links: false,
			sendsEmail: true
		};
		const [data, info] = await Promise.all([getWorkspace({ data: { workspaceId: params.workspaceId } }), getServerInfo()]);
		if (!data) throw notFound();
		return {
			...data,
			links: info.links === true,
			sendsEmail: info.sends_email
		};
	},
	component: lazyRouteComponent($$splitComponentImporter$2, "component")
});
/** Someone in the workspace: their role, and what you may change about them. */
/** Whether only owners and admins can invite people, or everyone. */
/** How high a role is here, for who may make sign-in links for whom: the
* primary owner, owners, admins, then members and guests. */
/** A sign-in link to send, with when it runs out, to copy. */
/** A sign-in link for yourself, to sign in on another device, or in the
* desktop app, without a code. */
// src/routes/w.$workspaceId.support.tsx
var $$splitComponentImporter$1 = () => import("./w._workspaceId.support-DGf8hjaM.js");
var Route$1 = createFileRoute("/w/$workspaceId/support")({
	ssr: false,
	head: () => ({ meta: [{ title: "Support · yaklet" }] }),
	component: lazyRouteComponent($$splitComponentImporter$1, "component")
});
// src/routes/w.$workspaceId.workflows.tsx
var $$splitComponentImporter = () => import("./w._workspaceId.workflows-CegIsGqg.js");
var Route = createFileRoute("/w/$workspaceId/workflows")({
	ssr: false,
	component: lazyRouteComponent($$splitComponentImporter, "component"),
	head: () => ({ meta: [{ title: "Workflows · yaklet" }] })
});
// src/routeTree.gen.ts
var IndexRoute = Route$8.update({
	id: "/",
	path: "/",
	getParentRoute: () => Route$9
});
var SigninRoute = Route$7.update({
	id: "/signin",
	path: "/signin",
	getParentRoute: () => Route$9
});
var WWorkspaceIdRoute = Route$6.update({
	id: "/w/$workspaceId",
	path: "/w/$workspaceId",
	getParentRoute: () => Route$9
});
var WWorkspaceIdIndexRoute = Route$5.update({
	id: "/",
	path: "/",
	getParentRoute: () => WWorkspaceIdRoute
});
var WWorkspaceIdRouteChildren = {
	WWorkspaceIdIntegrationsRoute: Route$4.update({
		id: "/integrations",
		path: "/integrations",
		getParentRoute: () => WWorkspaceIdRoute
	}),
	WWorkspaceIdKnowledgeRoute: Route$3.update({
		id: "/knowledge",
		path: "/knowledge",
		getParentRoute: () => WWorkspaceIdRoute
	}),
	WWorkspaceIdSettingsRoute: Route$2.update({
		id: "/settings",
		path: "/settings",
		getParentRoute: () => WWorkspaceIdRoute
	}),
	WWorkspaceIdSupportRoute: Route$1.update({
		id: "/support",
		path: "/support",
		getParentRoute: () => WWorkspaceIdRoute
	}),
	WWorkspaceIdWorkflowsRoute: Route.update({
		id: "/workflows",
		path: "/workflows",
		getParentRoute: () => WWorkspaceIdRoute
	}),
	WWorkspaceIdIndexRoute
};
var rootRouteChildren = {
	IndexRoute,
	SigninRoute,
	WWorkspaceIdRoute: WWorkspaceIdRoute._addFileChildren(WWorkspaceIdRouteChildren)
};
var routeTree = Route$9._addFileChildren(rootRouteChildren)._addFileTypes();
// src/router.tsx
var router_exports = /* @__PURE__ */ __exportAll({ getRouter: () => getRouter });
function getRouter() {
	return createRouter({
		routeTree,
		scrollRestoration: true,
		defaultPreload: "intent",
		defaultPreloadStaleTime: 0,
		defaultErrorComponent: RouteError
	});
}
export { Button as $, setAi as A, transferOwnership as B, removeApp as C, removeWebhook as D, removeSecret as E, setSecret as F, desktop as G, updateName as H, setUpServer as I, readTarget as J, launch as K, setWebTools as L, setCloudflare as M, setEmailMissed as N, requestCode as O, setModels as P, forgetDrafts as Q, signInWithLink as R, peekSignInLink as S, removeMember as T, updateWorkspace as U, updateMember as V, verifyCode as W, chatsForUser as X, safeReturn as Y, forgetChats as Z, getServerInfo as _, Route$3 as a, Link as at, newAppToken as b, Route$7 as c, addWebhook as d, Card as et, createApp as f, getMe as g, getRouter, getBalances as h, Route$2 as i, Problem as it, setAppScopes as j, revokeInvite as k, Route$8 as l, createWorkspace as m, Route as n, Field as nt, Route$4 as o, createInvite as p, messagePath as q, Route$1 as r, Page as rt, Route$5 as s, router_exports as t, CopyBox as tt, acceptInvite as u, makeMemberLink as v, removeCloudflare as w, newWebhookAddress as x, makeOwnLink as y, signOut as z };

//# sourceMappingURL=router-DfLuT44I.js.map