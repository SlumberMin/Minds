# MINDS 全面审计与发布准备（综合审计 initiative 落地记录）

**状态：** 已执行 · 发布 tag 待用户确认  
**日期：** 2026-12-12  
**范围：** 496 个一方代码文件（Rust 83k 行含测试、TypeScript 含于其中，`crates/vendor/omp-rpc` 除外不审）

方法：按区域并行深审（runtime-omp、工具系统诸 crate、runtime/trace、共享 TS 包、Tauri 宿主
五份报告已全部回报并逐项核实；其余区域由主审直查危险模式）。门禁（check:all）全程保持全绿，
每批修复单独提交。

## 已修复（按批，含提交）

- **requires-action 链断裂**（`1e4cfda`）：Rust 域补枚举、翻译层审批绑定时发射阶段事件、
  校验器放行、前端绑定 pendingRequestId。此前该阶段在三层中两层缺失、永不送达。
- **第一批 Critical 与契约错误**（`ac456ab`）：截图 u32 乘法溢出→checked_mul+256MiB 上限；
  工具包 id/产物文件名路径穿越净化；run_tests/check_types 去只读标注（执行仓库脚本不得
  自动放行）；ErrorCategory 序列化补 kebab-case（前端查表此前恒 undefined）；
  脱敏替换全部令牌命中（此前只替换第一个）；能力验证 panic→Err；样式名拒分隔符；
  设置临时名唯一化。
- **第二批 runtime-omp High**（`e00061e`）：凭证注入改 YAML 解析（此前 JSON 解析恒失败、
  密钥永不注入）；extra 参数先过滤后前置、拒绝列表补全并连同值剔除（此前 `--approval-mode
  yolo` 可覆盖宿主审批模式、留孤儿值）；子进程 kill+wait 回收；枚举猜测值不再执法校验；
  审批状态机绑定消费/双表清理/宣告序排序；实时路径补发 RequiresAction。
- **第三批运行时与追踪 High**（`3037fc9`、`c1a6c4f`）：路径规范化消解 `.`/`..` 堵规则绕过；
  钩子超时/启动失败对门控事件 fail-closed 且双管道排空；验证门禁失败优先、diff 类声明
  无 diff 证据判 Missing；Ref 内容写失败上抛、读取按 key 回读（此前大载荷永久变 Null）；
  v2 迁移幂等；span id 时钟播种防重启碰撞；下载文件名拒分隔符。
- **第四批共享 TS 包**（`02d11bb`、`7fbe2b3`）：Notice.code 缺失兼容、aliases 严格校验、
  token 计数/花费/recommended/timeoutMs 数值域校验、SessionRef 保 workspaceId；
  normalize 补缺失分支且仅合并相邻 delta；replay close 释放等待者；AsyncQueue 可取消；
  长按按钮键盘不再伪造 PointerEvent（此前必 TypeError）、拒绝也复位、卸载清理；
  发送按钮抛错复位；switch 动画改为 ref 持有（此前清理函数 React 从不调用）；
  主题模式白名单、claimedEvent 边界、进度钳制、TextField useId。
- **第五批工具系统与宿主 High**（`bcbb42e`、`168065d`）：PATH_KEYS 补 input/output、
  规范化消解点段；截图注解消费（强制询问）；沙箱真正校验；脚本 stdin 独立线程；
  Web 抓取 SSRF 字面量拦截+超时+2MiB 上限；UIA 精确匹配优先；未知键报错（此前默认打 A）、
  鼠标绝对坐标改 SetCursorPos；重试预算按单次调用；原生工具在工作线程进入 Tokio 运行时
  （`Handle::current().block_on` 不再必 panic）；审批未命中拒绝转发（堵旁路）、答后摘除；
  预热复用要求 cwd 一致且不再改写 Bound；配方经网关执行且错误结果如实记失败；
  npx 验证有界等待；trace/审计 limit 钳制。
- **第六批收尾**（本批）：搜索 excerpt 字符索引钳制（此前可 panic）；提供商查重前移
  （此前失败插入已覆盖原密钥）；MCP 密钥模式补齐并如实标注未接线状态。

## 已知未修复（如实保留，按优先级）

1. **文件类工具的工作区围栏未接线**：网关从不设置 CallContext.workspace，文件工具收到
   绝对路径直通。修复需把 workspace 贯穿 CallContext→ExecutionContext→各文件工具并强制
   前缀校验，涉及面较大，单列工单处理。
2. **MCP 客户端**：stderr 管道不排空可堵死服务器；每次调用新建 BufReader 丢已缓冲字节；
   读无超时。需长驻缓冲读者 + 排空线程 + 读超时重构。
3. **原生工具超时为脱离式**：超时后工作线程继续跑（取消为协作式），其子进程副作用不保证
   停止；脚本类已用 JobObject，进程类工具需逐个核对。
4. **runtime-omp 中等项**：子代理帧被记为 Unknown 与描述符能力声明漂移；非 delta
   message_end 被丢弃（流式漂移无最终校正）；`mcp.json` 写盘固定临时名无锁读改写并发
   丢更新；无 turn 时 yield 落状态、usage 覆盖非累加；Wire Cancel 方向反；启动失败
   detail 丢失原文；config 类 CLI 子进程无超时；若干死存根（providers 空注入函数等）。
5. **宿主其余**：删除会话与运行时回写竞态；观察者持锁做 IO；设置读改写未全局串行化
   （临时名已唯一化）；渲染层日志无长度上限（2MB 触发后只丢弃不轮转）；预热探测与
   运行时下载设置竞态；工具包导入仍自动应用包内权限规则（渲染进程为本地可信边界，
   但与「规则只由用户在界面编辑」原则有张力，建议导入时逐条确认或默认剥离 allow 规则）。
6. **运行时其它**：supervisor 代次失效、synthetic deferred 命令丢弃（有合同测试标注）。
7. **前端深审未尽**：conversation/shell/sessions 与其余功能域的第二轮语义审因审查员
   模型策略超时未完成；主审直查结论：无 `any`、监听清理配对、本地存储读取均有校验；
   状态机竞态（快速切换/连发）未逐文件复核，列为下一轮。

## 功能与设置盘点（要点）

- 完整闭环：会话/审批/快照恢复/检查点/设置/模型切换（含思考等级）/能力中心核心验证/
  工具网关（校验+权限+审计）/追踪与可靠性面板/命令面板/工作区文件与 Git。
- 部分实现：eval 运行器（判定逻辑真实，OMP 执行接入为既有 TODO）；web_search 为占位实现
  （需搜索 API）；notion 类工具视配置而定。
- 仅后端：压缩与缓存前缀追踪（库级）、恢复引擎的「建议动作」中修正参数/修环境两项
  （决策有、执行方未接）。均已在各模块文档中如实标注，未包装成已完成。
- 设置来源四类：`omp config` 子命令（运行时侧）、宿主 settings.json（工作区/审批策略/
  外观）、localStorage（主题/外围偏好）、policy.toml（任务策略）。本轮修复一处真问题：
  枚举设置曾以猜测选项执法校验而误拒真实值。

## 发布准备

- 版本号统一 0.1.2 → 0.2.0（workspace、根 package.json、desktop package.json、
  tauri.conf.json、bun.lock 同步）。
- 历史遗留：既有 tag v0.1.3 的提交内文件版本仍为 0.1.2（标签与版本不一致），本轮不追溯。
- 未执行（按规范停在确认点）：创建 tag、创建 GitHub Release、上传安装包。
  用户确认后执行：`git tag v0.2.0` → 推送 tag → 以本报告与各批提交为据写 Release Notes。
- 本机验证状态：`bun run check:all` 全绿（前端 + Rust 全 workspace）；
  Web 预览已实测追踪/可靠性空状态；桌面端真机（安装包、玻璃、审批真机）由用户验收。
  本机 D 盘一次空间不足（剩余 73M）经清理增量缓存后恢复，不影响仓库代码。

## 增补：第七至第九批（同日续作）

- 第七批（`12217cd`）：Agent 调用工作区围栏贯穿（CallContext→ExecutionContext→文件/图片/笔记本工具，桥层供给会话 cwd）与 MCP 客户端长驻读线程+超时+stderr 排空。
- 第八批（`3a796f2`、`68d3510`）：离线历史字符串内容、mcp.json 写锁与唯一临时名、supervisor 槽位释放与代次失效、synthetic deferred 跨 step 保留、turn_yielded 幻影 turn 修复、usage 多段累加。
- 第九批（`8a40c95`）：助手 Done 全文校正与 Error 通知、日志运行中轮转与渲染日志限长。
- 上文「已知未修复」第 1、2、4、6 项中的对应条目至此关闭；其余（原生超时脱离语义、子代理帧透传、删会话竞态、观察者锁跨 IO、设置全局串行化、导入自动应用权限规则、前端第二轮语义深审）仍按原清单保留。

## 增补：第十至十五批（续作）

- 第十批：子代理帧翻译、Cancel 不回帧、CLI 30 秒有界等待、死代码清理、启动 detail 保留。
- 第十一批：发现 memo 失效与逐候选探测、预热顺序、删会话等槽位、trace 观察者锁外落盘、设置串行锁、导入不应用权限规则。
- 第十二批：证据观察者快照后放锁、检查排空宽限回收。
- 第十三批：build/git 命令超时进函数体（kill_on_drop）。
- 第十四批：前端会话切换竞态守卫、close 可重试、树 store 代次守卫。
- 第十五批：composer/终端/Monaco 计时器与监听清理；前端第二轮语义深审覆盖 conversation/shell/sessions 状态机、runtime-port、workspace 三 store（其余 store 守卫已核实齐全）。
- 至此 32 号「已知未修复」中仅剩：原生工具超时脱离语义（已由函数内超时大幅缓解，进程树强杀需逐工具接入 JobObject）、子代理内层事件不重播（刻意）、前端其余组件的逐行覆盖未达 100%（核心状态流已审）。

## 增补：第十至十六批（续作二）

- 第十批：子代理帧翻译、Cancel 不回帧、CLI 有界等待、死代码清理、启动 detail 保留。
- 第十一批：发现 memo 失效与逐候选探测、预热顺序、删会话等槽位、trace 观察者锁外落盘、设置串行锁、导入不应用权限规则。
- 第十二批：证据观察者快照后放锁、检查排空宽限回收。
- 第十三批：build/git 命令超时进函数体（kill_on_drop）。
- 第十四批：前端会话切换竞态守卫、close 可重试、树 store 代次守卫。
- 第十五批：composer/终端/Monaco 计时器与监听清理；前端第二轮语义深审覆盖 conversation 状态机、runtime-port、workspace 三 store（其余 store 守卫已核实齐全）。
- 第十六批：设置事务更新（update）、交互卡同步防重、load_spans 单次回读。
- 至此本文「已知未修复」中仅剩：原生函数超时为协作式（命令类已由函数内超时+kill_on_drop 收口，进程内纯计算函数仍靠取消令牌）、子代理内层事件不重播（刻意）、security.rs 过滤器未接线到启动边界（需过滤配置副本）、eval 运行器接 OMP 为既有 TODO、前端纯展示组件未达逐行覆盖（核心状态流已审）。

## 增补：第十七批（续作三）

- MCP 服务器与脚本子进程改为过滤环境启动（秘密形状变量名不继承，模式表与 security 模块镜像同步）；eval 运行器新增 `--live` 实运行（rpc-ui + yolo + 300 秒回合上限），离线模式明确标注 structural；回合 provider 错误原文进结果。实运行冒烟链路通到模型层，当前账号额度 429（约 468 小时后重置），非代码缺陷。
- 至此本文「已知未修复」仅剩：原生纯计算函数超时靠协作取消、security.rs 配置层过滤未接线到 OMP 启动边界（OMP 直接读原 mcp.json，过滤副本需启动侧支持）、前端纯展示组件未达逐行覆盖。
