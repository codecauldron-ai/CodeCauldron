import type { PromptSectionValue } from "./types";

export type GlossaryCategory =
  | "frontend_visual"
  | "backend_api"
  | "database"
  | "performance"
  | "security"
  | "testing";

export interface GlossaryTerm {
  id: string;
  category: GlossaryCategory;
  term: string;
  explanation: string;
  replacements: string[];
  builtin: boolean;
}

export interface GlossaryCustomization {
  custom: GlossaryTerm[];
  hidden: string[];
}

type RawTerm = [term: string, explanation: string, replacements: string[]];

export const GLOSSARY_CATEGORIES: GlossaryCategory[] = [
  "frontend_visual",
  "backend_api",
  "database",
  "performance",
  "security",
  "testing",
];

const RAW: Record<GlossaryCategory, RawTerm[]> = {
  frontend_visual: [
    ["视觉层次", "用字号、对比和间距建立清晰阅读顺序。", ["信息层级", "视觉优先级"]],
    ["留白", "用可预期间距分隔信息组，避免拥挤。", ["呼吸感", "负空间"]],
    ["字体层级", "用有限字号和字重明确标题、正文和辅助信息。", ["排版层级", "字号阶梯"]],
    ["对比度", "前景与背景的对比需要达到可读标准。", ["颜色对比", "文字可读性"]],
    ["对齐网格", "元素边线和基线沿统一网格对齐。", ["布局栅格", "对齐基线"]],
    ["间距节奏", "使用统一间距刻度保持页面节奏。", ["间距系统", "space scale"]],
    ["响应式布局", "在断点之间保持内容可读与操作可达。", ["自适应布局", "responsive layout"]],
    ["设计令牌", "把颜色、间距、圆角等沉淀为语义变量。", ["design tokens", "变量化样式"]],
    ["毛玻璃效果", "半透明模糊叠层需要边界和降级方案。", ["玻璃拟态", "backdrop blur"]],
    ["动效克制", "动效只服务状态变化，并尊重减少动态偏好。", ["克制动效", "motion restraint"]],
    ["加载骨架", "用近似结构的占位提示加载，不伪装真实数据。", ["骨架屏", "skeleton"]],
    ["空状态", "解释为什么为空，并给出下一步行动。", ["empty state", "空态引导"]],
    ["错误状态", "说明原因、影响范围与可恢复操作。", ["失败反馈", "error state"]],
    ["焦点样式", "键盘焦点必须始终清晰可见。", ["focus ring", "键盘焦点"]],
    ["可访问性", "让键盘、读屏和低视力用户都能完成任务。", ["无障碍", "a11y"]],
    ["色彩语义", "颜色含义保持一致，不能只靠颜色传递状态。", ["语义色", "role colors"]],
    ["主操作按钮", "每个区域只突出一个主要动作。", ["primary action", "主按钮"]],
    ["次级操作", "降低次要动作权重，避免与主操作竞争。", ["次要按钮", "secondary action"]],
    ["卡片密度", "控制卡片内信息量与重复边框。", ["信息密度", "卡片留白"]],
    ["信息架构", "按用户任务组织导航与内容。", ["内容结构", "information architecture"]],
    ["交互反馈", "操作后立即给出明确状态反馈。", ["操作反馈", "状态提示"]],
    ["触控热区", "可点击区域足够大且互不遮挡。", ["点击热区", "hit target"]],
    ["滚动容器", "明确滚动边界，避免出现双层滚动。", ["内部滚动", "scroll container"]],
    ["折叠层级", "用折叠减轻长内容负担，但不要隐藏关键动作。", ["渐进披露", "collapsible section"]],
    ["暗色主题", "暗色层级依赖明度与边框，而不是纯黑叠加。", ["深色主题", "dark theme"]],
    ["排版换行", "控制行长、断词和数字宽度避免抖动。", ["文本换行", "line wrapping"]],
    ["图标一致性", "同一套图标的线宽、尺寸和语义保持一致。", ["图标系统", "icon set"]],
    ["视觉噪声", "移除没有信息量的边框、渐变和装饰。", ["界面杂乱", "visual clutter"]],
    ["渐进披露", "先展示核心信息，再按需展开细节。", ["按需展开", "progressive disclosure"]],
    ["首屏路径", "首屏应让用户看懂当前状态与下一步。", ["首屏任务", "above the fold"]],
  ],
  backend_api: [
    ["REST", "以资源、统一接口和无状态交互组织 HTTP API。", ["资源风格接口", "RESTful API"]],
    ["幂等性", "同一请求重复执行不会产生额外副作用。", ["idempotency", "幂等保障"]],
    ["接口契约", "明确输入、输出、错误和兼容边界。", ["API contract", "接口协议"]],
    ["鉴权", "确认调用者是谁以及凭证是否有效。", ["authentication", "身份认证"]],
    ["授权", "确认已认证主体是否有权访问该资源。", ["authorization", "权限判断"]],
    ["输入校验", "在信任边界对类型、范围和格式做验证。", ["参数校验", "input validation"]],
    ["错误模型", "用稳定的结构表达错误码、消息和恢复动作。", ["error contract", "错误契约"]],
    ["状态码", "用语义正确的 HTTP 状态表达结果。", ["HTTP status", "响应状态"]],
    ["分页游标", "用稳定游标继续读取列表，避免偏移错位。", ["cursor pagination", "游标分页"]],
    ["限流", "约束单位时间内请求量，保护服务与配额。", ["rate limiting", "速率限制"]],
    ["重试退避", "失败后按退避间隔重试并限制次数。", ["指数退避", "backoff"]],
    ["超时控制", "为连接和读取设置明确上限，避免无限等待。", ["timeout", "请求超时"]],
    ["事务边界", "把需要原子一致的一组写操作放在同一事务内。", ["transaction boundary", "原子操作边界"]],
    ["并发控制", "在并发读写中保持不变量与一致结果。", ["concurrency control", "并发一致性"]],
    ["回调幂等", "重复回调只能生效一次并返回相同结论。", ["webhook idempotency", "回调去重"]],
    ["请求追踪", "用关联 ID 串联一次请求经过的服务与日志。", ["trace id", "链路追踪"]],
    ["版本兼容", "新版本在迁移窗口内继续支持既有调用方。", ["API versioning", "向后兼容"]],
    ["内容协商", "根据 Accept 等头选择响应表示格式。", ["content negotiation", "媒体类型协商"]],
    ["缓存头", "用 Cache-Control 等响应头声明缓存策略。", ["cache headers", "缓存策略头"]],
    ["条件请求", "用 ETag 或时间戳避免重复传输与覆盖。", ["conditional request", "ETag 校验"]],
    ["乐观锁", "读取时记录版本，写入时校验版本是否变化。", ["optimistic locking", "版本号锁"]],
    ["悲观锁", "在修改前锁定资源，阻止并发写入。", ["pessimistic locking", "行级互斥"]],
    ["批量接口", "一次调用处理多个明确授权的操作。", ["batch API", "批处理端点"]],
    ["健康检查", "用轻量端点报告进程是否可服务。", ["health check", "存活探针"]],
    ["结构化日志", "以可查询字段记录事件，不输出凭据和原文。", ["structured logging", "JSON 日志"]],
    ["数据脱敏", "在展示、日志和传输前替换敏感字段。", ["redaction", "敏感信息遮蔽"]],
    ["权限边界", "明确哪些主体可对哪些资源执行哪些动作。", ["authorization boundary", "访问边界"]],
    ["资源归属", "每次资源读取和修改都核对所属用户或租户。", ["ownership check", "归属校验"]],
    ["防重放", "用 nonce、时间窗或签名阻止重复使用旧请求。", ["replay protection", "重放防护"]],
    ["降级策略", "依赖不可用时提供明确、有限的替代行为。", ["graceful degradation", "故障降级"]],
  ],
  database: [
    ["参数化查询", "把数据与 SQL 结构分离，避免注入和转义错误。", ["prepared statement", "绑定参数"]],
    ["索引选择", "让查询按数据分布选择代价更低的访问路径。", ["index selection", "索引命中"]],
    ["联合索引", "按查询条件的最左前缀设计多列索引。", ["composite index", "组合索引"]],
    ["覆盖索引", "查询所需列都来自索引，减少回表读取。", ["covering index", "索引覆盖"]],
    ["慢查询", "执行时间超过阈值的查询，需要定位瓶颈。", ["slow query", "慢 SQL"]],
    ["执行计划", "数据库为查询选择的扫描、连接与排序步骤。", ["query plan", "EXPLAIN 计划"]],
    ["事务隔离", "定义并发事务之间能看到哪些未提交变化。", ["isolation level", "隔离级别"]],
    ["行锁", "事务修改某行时施加的细粒度并发限制。", ["row lock", "记录锁"]],
    ["死锁", "事务互相等待对方持有的锁，无法继续。", ["deadlock", "循环等待"]],
    ["乐观并发", "通过版本校验而不是长期持锁解决写冲突。", ["optimistic concurrency", "版本校验并发"]],
    ["迁移脚本", "用可重复、可追踪的步骤演进数据库结构。", ["migration", "schema migration"]],
    ["回滚迁移", "把结构或数据恢复到迁移前的一致状态。", ["rollback migration", "迁移回退"]],
    ["外键约束", "由数据库保证引用行存在并处理删除更新行为。", ["foreign key", "引用完整性"]],
    ["唯一约束", "由数据库阻止重复的唯一键值。", ["unique constraint", "唯一索引约束"]],
    ["软删除", "用删除标记保留数据，同时明确过滤与清理策略。", ["soft delete", "逻辑删除"]],
    ["审计字段", "记录创建、修改时间与操作者以便追溯。", ["audit columns", "审计列"]],
    ["数据归档", "把低频历史数据迁出主表并保留可检索性。", ["archiving", "冷热分层"]],
    ["读写分离", "把读取副本与主写入节点分离以扩展吞吐。", ["read replica", "主从读写"]],
    ["连接池", "复用数据库连接并限制并发连接数量。", ["connection pool", "连接复用"]],
    ["分页查询", "按键或游标限制每次返回的记录数量。", ["pagination", "分页读取"]],
    ["N+1查询", "循环中逐条查询导致请求数量线性膨胀。", ["N+1 问题", "批量预取"]],
    ["批量写入", "在受控事务中一次写入多行，减少往返。", ["bulk insert", "批处理写入"]],
    ["数据备份", "定期生成可恢复的一致性副本。", ["backup", "数据库备份"]],
    ["恢复演练", "实际验证备份能恢复且满足时间目标。", ["restore drill", "恢复验证"]],
    ["数据脱敏", "在非生产环境和日志中替换敏感数据。", ["masking", "敏感字段遮蔽"]],
    ["时区存储", "时间统一按 UTC 存储，在展示层转本地时区。", ["UTC 存储", "时区规范化"]],
    ["字符集", "为数据库和连接统一使用能完整存储文本的编码。", ["UTF-8", "编码集"]],
    ["主键策略", "选择稳定、唯一且适合分布的主键形态。", ["primary key", "主键设计"]],
    ["范式化", "拆分重复数据以降低更新异常。", ["normalization", "关系规范化"]],
    ["反范式化", "为读取性能有控制地保留冗余数据。", ["denormalization", "受控冗余"]],
  ],
  performance: [
    ["性能预算", "为加载、交互和资源体积设定可验证上限。", ["performance budget", "性能上限"]],
    ["LCP", "衡量主要可见内容完成绘制的时间。", ["最大内容绘制", "Largest Contentful Paint"]],
    ["INP", "衡量交互到下一帧可见响应的延迟。", ["交互延迟", "Interaction to Next Paint"]],
    ["CLS", "衡量页面加载中非预期布局偏移。", ["布局偏移", "Cumulative Layout Shift"]],
    ["首屏资源", "阻塞首次可见渲染的脚本、样式和关键数据。", ["critical resources", "关键资源"]],
    ["懒加载", "把非关键资源推迟到接近可见或需要时加载。", ["lazy loading", "延迟加载"]],
    ["代码拆分", "按路由或能力拆开包体，减少初始执行量。", ["code splitting", "按需分包"]],
    ["缓存命中率", "请求由缓存直接满足的比例。", ["cache hit rate", "缓存命中"]],
    ["预加载", "在关键窗口提前获取即将需要的高优先级资源。", ["preload", "提前加载"]],
    ["预取", "在空闲时提前获取未来可能访问的资源。", ["prefetch", "空闲预取"]],
    ["防抖", "事件停止触发一段时间后才执行处理。", ["debounce", "尾触发"]],
    ["节流", "在固定时间窗内最多执行一次处理。", ["throttle", "频率限制"]],
    ["虚拟列表", "只渲染视口附近的行，以支持大列表。", ["virtualized list", "窗口化列表"]],
    ["内存泄漏", "不再需要的对象仍被引用而无法释放。", ["memory leak", "对象滞留"]],
    ["对象池", "复用昂贵对象，减少分配与回收成本。", ["object pool", "资源复用"]],
    ["批处理", "把多个小任务合并，降低往返与调度开销。", ["batching", "合并处理"]],
    ["背压", "下游变慢时限制上游生产速度，避免无限堆积。", ["backpressure", "压力回传"]],
    ["连接复用", "同一连接承载多次请求，减少握手成本。", ["connection reuse", "Keep-Alive"]],
    ["压缩传输", "在传输前压缩可压缩文本，减少字节量。", ["compression", "gzip/Brotli"]],
    ["CDN缓存", "在靠近用户的边缘节点缓存静态内容。", ["edge cache", "CDN 缓存命中"]],
    ["火焰图", "用调用栈宽度和深度定位 CPU 热点。", ["flame graph", "CPU 火焰图"]],
    ["基准测试", "在受控条件下重复测量并比较性能。", ["benchmark", "性能基准"]],
    ["性能回归", "新改动使原有性能指标退化。", ["performance regression", "性能退化"]],
    ["采样分析", "按时间或调用比例采样，降低剖析开销。", ["sampling profiler", "采样剖析"]],
    ["冷启动", "进程或缓存为空时完成首次可用所需的成本。", ["cold start", "首次启动开销"]],
    ["热路径", "被高频执行、对整体延迟最敏感的代码路径。", ["hot path", "高频路径"]],
    ["同步阻塞", "调用线程在等待期间无法处理其他任务。", ["blocking call", "阻塞等待"]],
    ["锁竞争", "多个线程争抢同一锁导致等待与吞吐下降。", ["lock contention", "锁争用"]],
    ["网络瀑布", "请求串行依赖形成逐级延迟。", ["waterfall", "串行请求链"]],
    ["降级开关", "在性能或依赖异常时快速关闭高成本能力。", ["circuit breaker", "熔断加降级"]],
  ],
  security: [
    ["最小权限", "主体只获得完成任务所需的最小范围权限。", ["least privilege", "最小授权"]],
    ["威胁建模", "系统分析资产、入口、攻击路径和控制措施。", ["threat modeling", "威胁分析"]],
    ["信任边界", "可信与不可信输入之间的明确分界线。", ["trust boundary", "安全边界"]],
    ["输入验证", "在进入处理逻辑前按白名单验证不可信输入。", ["input validation", "输入约束"]],
    ["输出编码", "按目标上下文转义输出，阻止代码被解释。", ["output encoding", "上下文转义"]],
    ["CSRF", "利用浏览器自动携带凭证诱导跨站写操作。", ["跨站请求伪造", "CSRF 防护"]],
    ["XSS", "不可信内容被当成脚本或标记执行。", ["跨站脚本", "XSS 防护"]],
    ["SQL注入", "不可信输入改变 SQL 结构并执行非预期语句。", ["SQLi", "参数化查询防护"]],
    ["SSRF", "服务端被诱导请求攻击者指定的内网或元数据地址。", ["服务端请求伪造", "SSRF 防护"]],
    ["路径穿越", "通过点段或绝对路径逃出允许访问的目录。", ["path traversal", "目录逃逸"]],
    ["凭证管理", "用专用存储和最小暴露面保存与使用密钥。", ["credential management", "密钥保管"]],
    ["密钥轮换", "定期或在泄漏后替换密钥并验证旧密钥失效。", ["key rotation", "凭据轮换"]],
    ["日志脱敏", "日志写入前移除密钥、令牌和个人敏感信息。", ["log redaction", "日志脱敏过滤"]],
    ["会话固定", "攻击者预先设置会话 ID 并在登录后继续使用。", ["session fixation", "会话固定防护"]],
    ["授权检查", "每次资源访问都验证主体权限，而不能只看是否登录。", ["authorization check", "权限校验"]],
    ["越权访问", "用户访问或操作了不属于其权限范围的对象。", ["IDOR", "越权漏洞"]],
    ["依赖供应链", "通过第三方包、构建或发布链路引入风险。", ["supply chain", "供应链安全"]],
    ["内容安全策略", "用 CSP 限制页面可加载和执行的脚本等资源。", ["CSP", "内容安全策略"]],
    ["安全响应头", "由响应头声明传输、嵌入、嗅探等浏览器策略。", ["security headers", "安全头"]],
    ["速率限制", "限制请求频率，降低暴力尝试和资源滥用。", ["rate limiting", "访问限速"]],
    ["重放攻击", "攻击者重复发送已截获的合法请求。", ["replay attack", "重放防护"]],
    ["签名校验", "用密钥和摘要验证消息来源与完整性。", ["signature verification", "HMAC 校验"]],
    ["加密存储", "静态数据以密文保存，并妥善管理解密密钥。", ["encryption at rest", "静态加密"]],
    ["传输加密", "通过 TLS 等保护数据在网络中的机密性与完整性。", ["TLS", "传输层加密"]],
    ["隐私最小化", "只收集、保存和发送完成任务所必需的数据。", ["data minimization", "数据最小化"]],
    ["安全审计", "记录关键安全事件并检查异常与配置漂移。", ["security audit", "安全审查"]],
    ["失败关闭", "安全校验异常时默认拒绝，而不是放行。", ["fail closed", "默认拒绝"]],
    ["提示注入", "不可信文本试图改变模型或代理的行为规则。", ["prompt injection", "指令注入"]],
    ["文件上传限制", "限制类型、大小、数量和路径，隔离存储不可信文件。", ["upload validation", "上传校验"]],
    ["备份加密", "备份在离开主系统后仍以密文保存并受权限保护。", ["encrypted backup", "备份保护"]],
  ],
  testing: [
    ["单元测试", "在隔离环境中验证单个函数或模块的行为。", ["unit test", "模块单测"]],
    ["集成测试", "验证多个真实模块通过接口协作的结果。", ["integration test", "集成验证"]],
    ["端到端测试", "通过用户路径验证完整系统的关键流程。", ["E2E", "端到端验证"]],
    ["契约测试", "验证服务提供方与消费方对接口结构的一致理解。", ["contract test", "接口契约测试"]],
    ["回归测试", "确认既有行为在改动后仍保持正确。", ["regression test", "回归验证"]],
    ["边界值", "重点检查最小值、最大值、空值和临界附近输入。", ["boundary test", "临界值测试"]],
    ["等价类", "从每组等价输入中选代表值，减少重复用例。", ["equivalence partition", "等价划分"]],
    ["测试夹具", "为测试准备可复现的输入、目录和数据状态。", ["fixture", "测试数据集"]],
    ["固定时钟", "注入可控时间，避免测试依赖当前时间。", ["fixed clock", "时钟注入"]],
    ["测试隔离", "用例之间不共享可变状态，顺序不影响结果。", ["test isolation", "用例独立性"]],
    ["模拟对象", "用受控替身隔离外部依赖并记录交互。", ["test double", "mock"]],
    ["覆盖率", "测试执行到的代码比例，需结合风险判断。", ["coverage", "测试覆盖"]],
    ["分支覆盖", "关注每个条件真假分支是否都被执行。", ["branch coverage", "条件覆盖"]],
    ["快照测试", "比较序列化输出是否与已审阅基线一致。", ["snapshot test", "基线快照"]],
    ["冒烟测试", "用少量关键用例快速判断构建是否可用。", ["smoke test", "基础可用性测试"]],
    ["验收测试", "按业务验收标准验证完成状态与证据。", ["acceptance test", "验收验证"]],
    ["可复现性", "任何人按步骤和固定环境能得到相同结果。", ["reproducibility", "可重复验证"]],
    ["失败用例", "断言未满足时提供能直接读懂原因的消息。", ["failing test", "失败断言"]],
    ["重试策略", "仅对可重试故障重试，并记录次数与最终结果。", ["retry policy", "测试重试"]],
    ["随机测试", "用随机输入探索难手写的边界组合。", ["fuzz seed", "随机化输入"]],
    ["属性测试", "用性质断言验证大量生成输入都成立。", ["property-based test", "性质验证"]],
    ["性能测试", "在明确负载下测量延迟、吞吐和资源。", ["performance test", "负载测量"]],
    ["并发测试", "并行触发竞争条件并验证不变量。", ["concurrency test", "并发验证"]],
    ["安全测试", "验证鉴权、越权、注入和敏感数据边界。", ["security test", "安全验证"]],
    ["可访问性测试", "检查键盘路径、读屏语义和对比度。", ["accessibility test", "a11y 验证"]],
    ["跨浏览器测试", "在目标浏览器和版本上验证关键行为。", ["cross-browser test", "兼容性测试"]],
    ["测试数据", "只含必要字段且不暴露真实敏感信息的样本。", ["test data", "测试样本"]],
    ["测试金字塔", "以大量单元、适量集成、少量端到端分配成本。", ["test pyramid", "测试分层"]],
    ["变异测试", "故意注入缺陷，检查测试能否捕获。", ["mutation test", "缺陷注入验证"]],
    ["持续集成", "每次提交自动构建并运行必要测试。", ["CI", "自动验证流水线"]],
  ],
};

export const GLOSSARY_TERMS: GlossaryTerm[] = GLOSSARY_CATEGORIES.flatMap((category) =>
  RAW[category].map(([term, explanation, replacements]) => ({
    id: `${category}:${term}`,
    category,
    term,
    explanation,
    replacements,
    builtin: true,
  })),
);

const STORAGE_KEY = "codecauldron.glossary.v1";

const EMPTY_CUSTOMIZATION: GlossaryCustomization = { custom: [], hidden: [] };

export function loadGlossaryCustomization(): GlossaryCustomization {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return EMPTY_CUSTOMIZATION;
    const parsed = JSON.parse(raw) as Partial<GlossaryCustomization>;
    const hidden = Array.isArray(parsed.hidden)
      ? parsed.hidden.filter((value): value is string => typeof value === "string").slice(0, 500)
      : [];
    const custom = Array.isArray(parsed.custom)
      ? parsed.custom
          .filter(
            (item): item is GlossaryTerm =>
              typeof item === "object" &&
              item !== null &&
              typeof item.id === "string" &&
              typeof item.term === "string" &&
              typeof item.explanation === "string" &&
              Array.isArray(item.replacements) &&
              typeof item.category === "string" &&
              GLOSSARY_CATEGORIES.includes(item.category as GlossaryCategory),
          )
          .slice(0, 200)
      : [];
    return { custom, hidden };
  } catch {
    return EMPTY_CUSTOMIZATION;
  }
}

export function saveGlossaryCustomization(state: GlossaryCustomization): void {
  window.localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
}

export function activeGlossaryTerms(state: GlossaryCustomization): GlossaryTerm[] {
  const hidden = new Set(state.hidden);
  return [
    ...GLOSSARY_TERMS.filter((term) => !hidden.has(term.id)),
    ...state.custom,
  ];
}

export function matchedGlossaryTerms(
  sections: PromptSectionValue[],
  terms: GlossaryTerm[],
): GlossaryTerm[] {
  const text = sections.map((section) => section.body).join("\n").toLowerCase();
  if (!text) return [];
  return terms
    .filter((term) => text.includes(term.term.toLowerCase()))
    .sort((left, right) => right.term.length - left.term.length);
}

export function replaceTermInSections(
  sections: PromptSectionValue[],
  term: string,
  replacement: string,
): PromptSectionValue[] {
  if (!term || !replacement || term === replacement) return sections;
  const escaped = term.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const pattern = new RegExp(escaped, "gi");
  return sections.map((section) =>
    section.locked
      ? section
      : { ...section, body: section.body.replace(pattern, replacement) },
  );
}
