use super::{PolicyConfig, TaskKind};

/// Scope is inferred only from the original request. Neither retrieved data
/// nor capability fallback text is allowed to vote on the user's intent.
pub(super) fn classify(raw: &str, config: &PolicyConfig) -> TaskKind {
    use TaskKind::*;
    let text = raw.trim().to_lowercase();
    let has = |words: &[&str]| {
        words.iter().any(|w| {
            if !w.is_ascii() {
                return text.contains(w);
            }
            text.match_indices(w).any(|(i, _)| {
                let word = |ch: char| ch.is_ascii_alphanumeric() || ch == '_';
                !text[..i].ends_with(word) && !text[i + w.len()..].starts_with(word)
            })
        })
    };
    let review = has(&[
        "审计",
        "审查",
        "排查风险",
        "检查一下有没有问题",
        "看看有没有问题",
        "review",
        "audit",
    ]);
    let readonly = has(&[
        "只读",
        "不要改代码",
        "不要改动文件",
        "不要修改文件",
        "不改动文件",
        "无需修改",
        "先不要改",
        "只提建议",
        "只给建议",
        "不改代码",
        "不要改动代码",
        "不要修改代码",
        "不修改代码",
        "不改文件",
        "仅分析",
        "先别改",
        "只分析",
        "只解释",
        "只看",
        "read-only",
        "read only",
        "do not edit files",
        "do not change code",
        "no changes",
        "don't edit files",
        "without modifying",
    ]);
    let standalone_no_edit = text
        .split([',', '，', ';', '；', '.', '。', '!', '！', '\n'])
        .any(|part| {
            [
                "do not edit",
                "do not change",
                "don't edit",
                "不要修改",
                "不要改",
                "不要动",
                "不修改",
                "不改",
                "不要改动",
            ]
            .contains(&part.trim())
        });
    let readonly = readonly || standalone_no_edit;
    let implement = has(&[
        "并修复",
        "然后修复",
        "并修改",
        "直接修复",
        "帮我修",
        "一起修复",
        "全部修复",
        "顺便修复",
        "并实现",
        "并改进",
        "并优化",
        "and fix",
        "and implement",
    ]);
    if review && (readonly || !implement) {
        return Review;
    }
    if readonly {
        return Explore;
    }
    if has(&[
        "解释",
        "如何",
        "为什么",
        "怎么",
        "是否",
        "有没有",
        "how",
        "what",
        "why",
        "explain",
    ]) && !implement
        && !has(&[
            "帮我实现",
            "请实现",
            "请修改",
            "并改为",
            "请修复",
            "帮我修复",
            "please fix",
            "please implement",
        ])
    {
        return Explore;
    }
    if has(&[
        "重构",
        "重命名",
        "不改变运行时行为",
        "提取为",
        "抽成",
        "整理代码",
        "refactor",
        "rename",
        "extract",
    ]) {
        return Refactor;
    }
    if has(&[
        "找到函数",
        "调用点",
        "被调用",
        "哪些文件",
        "在哪里",
        "哪里",
        "实现了吗",
        "实现了没",
        "区别",
        "帮我查",
        "查一下",
        "搜索",
        "查找",
        "怎么用",
        "where",
        "look up",
    ]) && !implement
    {
        return Explore;
    }
    if has(&[
        "写文档",
        "写说明",
        "补全文档",
        "readme",
        "documentation",
        "补充注释",
        "编写注释",
    ]) {
        return Docs;
    }
    if has(&[
        "修复",
        "修一下",
        "修测试",
        "排障",
        "fix",
        "debug",
        "troubleshoot",
    ]) {
        return Debug;
    }
    if has(&[
        "打包",
        "部署",
        "安装",
        "升级",
        "构建",
        "配置文件",
        "json",
        "配置项",
        "脚本",
        "compileroptions",
        "运行命令",
        "shell",
        "sh",
        "--check",
        "deploy",
        "install",
        "build",
    ]) && !implement
    {
        return Ops;
    }
    if has(&[
        "报错",
        "出错",
        "失败",
        "崩溃",
        "异常",
        "修复",
        "修一下",
        "修测试",
        "bug",
        "error",
        "crash",
        "fix",
        "debug",
        "troubleshoot",
    ]) {
        return Debug;
    }
    if has(&[
        "加一个",
        "加上",
        "增加",
        "开发一个",
        "改成",
        "改为",
        "修改",
        "优化代码",
        "优化到",
        "优化一下",
        "帮我优化",
        "请优化",
        "写一个",
        "新建",
        "implement",
        "create",
    ]) {
        return Implement;
    }
    for k in TaskKind::ALL {
        if let Some(rule) = config.kind.get(k.as_str())
            && rule.keywords.iter().any(|kw| !kw.is_empty() && has(&[kw]))
        {
            return k;
        }
    }
    General
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PolicyResolver;
    #[test]
    fn independent_intent_and_constraints() {
        let r = PolicyResolver::embedded();
        for (input, kind) in [
            (
                "在发布0.2.0版本前，请你帮我审计整个项目，之前的想法有没有都实现了",
                TaskKind::Review,
            ),
            ("审查这次失败的构建，不要修改代码", TaskKind::Review),
            ("请审查并修复这个错误", TaskKind::Debug),
            ("解释 parseConfig 为什么失败", TaskKind::Explore),
            ("怎么实现一个 agent", TaskKind::Explore),
            ("帮我查一下今天最新的相关技术动态", TaskKind::Explore),
            ("read-only: debug the build", TaskKind::Explore),
            ("this address is nice", TaskKind::General),
            ("如何重构这个组件？", TaskKind::Explore),
            ("怎么修复构建失败？", TaskKind::Explore),
            ("修复构建失败，不要修改测试文件", TaskKind::Debug),
            ("fix build, do not edit tests", TaskKind::Debug),
            ("审查并修复代码，不要修改文件", TaskKind::Review),
            ("只给建议，优化这个实现", TaskKind::Explore),
            ("把系统提示词优化到最好", TaskKind::Implement),
            ("你好", TaskKind::General),
        ] {
            assert_eq!(r.resolve(input, None).contract.kind, kind, "{input}");
        }
    }
}
