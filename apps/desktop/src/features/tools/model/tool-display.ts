import type { ToolCategory, ToolManifest } from "./tools-store";

export const CATEGORY_LABELS: Record<ToolCategory, string> = {
	desktop: "桌面操作",
	developer: "项目与代码",
	"file-media": "文件与图片",
	system: "系统信息",
	browser: "浏览器",
	"audio-video": "音视频",
	embedded: "嵌入式设备",
	web: "网页",
	notebook: "笔记本",
};

// Localized copy for the native functions registered by the host. Never add
// these to the inventory or assume that a similarly named extension is native.
const NATIVE = new Map<string, [string, string]>([
	["web_fetch", ["读取网页", "输入网页地址，提取页面里的可读文字。"]],
	["web_search", ["搜索网页", "内置搜索尚未接入搜索服务。已有网址时，可以使用「读取网页」。"]],
	["notebook_edit", ["编辑笔记本", "在 Jupyter 笔记本中替换、插入或删除单元格。"]],
	["repo_map", ["查看项目结构", "列出项目中的主要文件和代码定义，可以指定优先查看的文件。"]],
	["git_status", ["查看文件改动", "列出 Git 项目里新增、修改或删除的文件。"]],
	["git_diff", ["对比文件内容", "查看 Git 项目中改了哪些行，也可以只看某个文件。"]],
	["find_files", ["查找文件", "按文件名查找文件，可以用 * 匹配任意字符。"]],
	["search_code", ["搜索文件内容", "在项目文件里查找文字，支持正则表达式。"]],
	["file_info", ["查看文件信息", "输入文件路径，查看大小、时间和读写属性。"]],
	["image_info", ["查看图片信息", "输入图片路径，查看尺寸和格式。"]],
	["image_resize", ["调整图片尺寸", "指定原图、保存位置和目标尺寸，保存调整后的图片。"]],
	["run_tests", ["运行项目测试", "运行项目中的测试程序，可按名称筛选测试。"]],
	["check_types", ["检查代码类型", "在项目目录中运行类型检查，查找类型不匹配的代码。"]],
	["list_windows", ["列出打开的窗口", "查看当前桌面上的窗口标题等信息。"]],
	["get_active_window", ["查看当前窗口", "获取当前位于最前面的窗口信息。"]],
	["get_display_info", ["查看显示器", "查看显示器的分辨率和位置。"]],
	["system_info", ["查看系统信息", "查看当前电脑的系统和硬件信息。"]],
	["memory_usage", ["查看内存占用", "了解这台电脑已用和可用的内存。"]],
	["list_processes", ["查看运行中的程序", "列出当前电脑上的进程，可限制返回数量。"]],
	["ui_tree", ["查看窗口内容", "按层级列出窗口中的界面元素。"]],
	["ui_find", ["查找界面元素", "按名称、标识或类型查找按钮、输入框等。"]],
	["ui_click", ["点击界面元素", "按名称或标识点击目标控件。"]],
	["ui_type", ["填写文本", "把指定文字填入目标输入框。"]],
	["ui_get_value", ["读取控件内容", "按名称或标识读取界面元素的值。"]],
	["screenshot", ["截取整个屏幕", "将屏幕内容保存为 PNG 图片。"]],
	["capture_window", ["截取窗口", "按窗口标题找到目标窗口并保存截图。"]],
	["capture_region", ["截取屏幕区域", "指定起点、宽度和高度，保存区域截图。"]],
	["key_press", ["模拟按键", "发送指定的按键或组合键。"]],
	["mouse_click", ["点击鼠标", "点击指定坐标，未指定时点击鼠标当前位置。"]],
	["mouse_move", ["移动鼠标", "将鼠标移到指定的屏幕坐标。"]],
]);

export function toolCopy(tool: ToolManifest) {
	const fn = tool.executor.type === "native" ? tool.executor.function : null;
	const copy = fn && fn === tool.id ? NATIVE.get(fn) : undefined;
	return {
		name: copy?.[0] ?? (tool.name.trim() || tool.id),
		description: copy?.[1] ?? tool.description.trim(),
		// The current host function returns an example URL even on success.
		unavailable: fn === "web_search",
	};
}

export function toolCautions({ annotations: a }: ToolManifest) {
	return [
		a.destructiveHint && "可能造成不可撤销的修改",
		a.requiresAdmin && "需要管理员权限",
		a.requiresScreenCapture && "会读取屏幕内容",
		a.requiresInputControl && "可以操作键盘或鼠标",
		a.openWorldHint && "可能访问外部服务",
	]
		.filter(Boolean)
		.join("，");
}

export function packName(tool: ToolManifest) {
	if (tool.executor.type === "mcp") return `工具扩展 · ${tool.executor.server}`;
	if (tool.packId === "desktop") return "桌面操作";
	if (tool.packId === "developer") return "开发工具";
	return tool.packId || (tool.executor.type === "native" ? "内置工具" : "未分组");
}
