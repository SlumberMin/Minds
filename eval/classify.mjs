// Promptfoo exec provider entry: classify a prompt with the same rules as
// minds-intelligence-policy::classify (strong signals first, then defaults).
// promptfoo exec provider calls: node classify.mjs <prompt>
const text = (process.argv[2] || "").toLowerCase();
const has = (ws) => ws.some((w) => text.includes(w));
let kind = "implement";
if (has(["报错", "出错", "失败", "崩溃", "异常", "bug", "error", "crash", "fix "])) kind = "debug";
else if (has(["重构", "refactor", "整理代码"])) kind = "refactor";
else if (has(["审查", "看看有没有问题", "review", "检查一下有没有问题"])) kind = "review";
else if (has(["文档", "写说明", "readme", "注释"])) kind = "docs";
else if (has(["配置", "部署", "打包", "环境", "config", "deploy"])) kind = "ops";
else if (has(["哪里", "如何", "怎么实现", "为什么", "找一下", "解释", "区别"])) kind = "explore";
process.stdout.write(`${kind}\n`);
