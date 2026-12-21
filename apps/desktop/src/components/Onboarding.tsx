import { useEffect, useState } from "react";
import {
  IconAccounts,
  IconChats,
  IconClose,
  IconQueue,
  IconSend,
  IconSettings,
  IconTransfers,
} from "./Icons";

export const ONBOARDING_KEY = "tdl.next.onboarding.v1";

interface OnboardingProps {
  signedIn: boolean;
  namespace: string | null;
  /** 关闭引导（跳过或完成）。父组件负责写入已读标记。 */
  onFinish: () => void;
  /** 完成引导并打开登录向导。 */
  onGoLogin: () => void;
  /** 完成引导并跳到网络代理设置。 */
  onGoSettings: () => void;
}

const STEPS = ["欢迎", "登录与网络", "开始使用"] as const;

const FEATURES = [
  {
    icon: IconTransfers,
    title: "断点续传下载",
    desc: "链接或导出 JSON 一键解析，按扩展名、MIME 与大小过滤，预览后再落盘。",
  },
  {
    icon: IconQueue,
    title: "实时传输队列",
    desc: "分块进度、速度与剩余时间实时刷新，支持暂停、取消与恢复，带吞吐曲线。",
  },
  {
    icon: IconChats,
    title: "会话与媒体浏览",
    desc: "按类型筛选会话，分页浏览图片、视频、音频与文件，点选即可加入下载。",
  },
  {
    icon: IconSend,
    title: "上传 · 转发 · 推流",
    desc: "上传本地文件、转发或克隆消息，还可把媒体推到本地 127.0.0.1 用播放器观看。",
  },
];

const METHODS = [
  { tag: "推荐", title: "扫码登录", desc: "用手机 Telegram 扫描二维码，两步验证账号会继续询问密码。" },
  { tag: "短信", title: "手机验证码", desc: "输入带国家码的手机号接收登录码，同样支持两步验证密码。" },
  { tag: "迁移", title: "导入 Desktop 数据", desc: "读取 Telegram Desktop 的 tdata 目录，选择已有账号直接迁入。" },
];

export default function Onboarding({ signedIn, namespace, onFinish, onGoLogin, onGoSettings }: OnboardingProps) {
  const [step, setStep] = useState(0);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onFinish();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onFinish]);

  const last = step === STEPS.length - 1;

  return (
    <div className="onboarding-backdrop" role="dialog" aria-modal="true" aria-label="新手上路">
      <div className="onboarding">
        <header className="onboarding-top">
          <div className="onboarding-brand">
            <span className="ob-orb" aria-hidden="true">
              <IconTransfers size={18} />
            </span>
            <div>
              <strong>TDL Next 桌面端</strong>
              <small>快速上手 · {STEPS[step]}</small>
            </div>
          </div>
          <div className="onboarding-top-right">
            <div className="ob-dots" aria-label="引导步骤">
              {STEPS.map((label, index) => (
                <button
                  key={label}
                  type="button"
                  className={`ob-dot${index === step ? " active" : ""}${index < step ? " passed" : ""}`}
                  onClick={() => setStep(index)}
                  aria-label={`第 ${index + 1} 步：${label}`}
                  aria-current={index === step ? "step" : undefined}
                >
                  <span>{index + 1}</span>
                  <em>{label}</em>
                </button>
              ))}
            </div>
            <button type="button" className="icon-btn" onClick={onFinish} aria-label="跳过引导">
              <IconClose size={16} />
            </button>
          </div>
        </header>

        <div className="onboarding-body">
          {step === 0 ? (
            <>
              <div className="ob-hero">
                <h1>把 Telegram 的文件，搬进你的桌面</h1>
                <p>
                  登录自己的账号，浏览会话里的媒体，批量下载、上传或转发到任意会话，全程实时进度与断点续传。
                  引擎直接内嵌在桌面进程里，不依赖命令行窗口。
                </p>
              </div>
              <div className="ob-grid">
                {FEATURES.map((f) => {
                  const Icon = f.icon;
                  return (
                    <div key={f.title} className="ob-feature">
                      <span className="ob-feature-icon">
                        <Icon size={18} />
                      </span>
                      <div>
                        <strong>{f.title}</strong>
                        <p>{f.desc}</p>
                      </div>
                    </div>
                  );
                })}
              </div>
            </>
          ) : null}

          {step === 1 ? (
            <>
              <div className="ob-hero compact">
                <h1>先连上自己的账号</h1>
                <p>三种登录方式任选其一；每个账号使用独立的命名空间，会话、队列与本地数据互不干扰。</p>
              </div>
              <div className="ob-methods">
                {METHODS.map((m, index) => (
                  <div key={m.title} className="ob-method">
                    <span className="ob-method-index">{index + 1}</span>
                    <div className="ob-method-text">
                      <div className="ob-method-title">
                        <strong>{m.title}</strong>
                        <span className="tag">{m.tag}</span>
                      </div>
                      <p>{m.desc}</p>
                    </div>
                  </div>
                ))}
              </div>
              <div className="ob-note">
                <span className="ob-note-icon">
                  <IconSettings size={17} />
                </span>
                <div>
                  <strong>网络连不上 Telegram？</strong>
                  <p>
                    在「设置 → 网络代理」里选择手动代理并填写 <code>socks5://127.0.0.1:端口</code> 或{" "}
                    <code>http://127.0.0.1:端口</code>，保存后引擎会立即用新配置重连，无需重启应用。
                    也可以先设置环境变量 <code>TDLN_PROXY</code> 再启动。
                  </p>
                </div>
              </div>
            </>
          ) : null}

          {step === 2 ? (
            <>
              <div className="ob-hero compact">
                <h1>接下来做什么</h1>
                <p>
                  {signedIn
                    ? `当前已登录命名空间 ${namespace ?? "default"}，可以直接开始搬文件。`
                    : "按下面的顺序，三步就能跑通第一次传输。"}
                </p>
              </div>
              <ol className="ob-steps">
                <li>
                  <span className="ob-step-no">1</span>
                  <div>
                    <strong>{signedIn ? "确认账号" : "登录 Telegram 账号"}</strong>
                    <p>
                      {signedIn
                        ? "在「账号」页可以切换多个账号，也可以退出当前账号重新登录。"
                        : "在「账号」页点击「登录 Telegram」，扫码或验证码完成登录。"}
                    </p>
                  </div>
                </li>
                <li>
                  <span className="ob-step-no">2</span>
                  <div>
                    <strong>下载或浏览媒体</strong>
                    <p>
                      在「下载」页粘贴消息链接、导出 JSON 或先预览过滤规则；也可以在「会话」页挑媒体直接下载，
                      在「发送」页上传文件或转发消息。
                    </p>
                  </div>
                </li>
                <li>
                  <span className="ob-step-no">3</span>
                  <div>
                    <strong>在「传输」页盯进度</strong>
                    <p>
                      查看速度、剩余时间与吞吐曲线，随时暂停、恢复或取消下载任务；中断后恢复会从已完成的分块继续。
                    </p>
                  </div>
                </li>
              </ol>
              <div className="ob-tip">
                <IconAccounts size={16} />
                <span>数据目录、代理配置与运行信息都在「设置」页；任何时候都可以从那里重新打开本引导。</span>
              </div>
            </>
          ) : null}
        </div>

        <footer className="onboarding-foot">
          <button type="button" className="link-btn" onClick={onFinish}>
            跳过引导
          </button>
          <div className="onboarding-actions">
            {step > 0 ? (
              <button type="button" className="btn ghost" onClick={() => setStep((s) => s - 1)}>
                上一步
              </button>
            ) : null}
            {step === 1 ? (
              <button type="button" className="btn ghost" onClick={onGoSettings}>
                <IconSettings size={15} />
                去配置代理
              </button>
            ) : null}
            {last ? (
              <>
                <button type="button" className="btn ghost" onClick={onGoSettings}>
                  <IconSettings size={15} />
                  设置代理
                </button>
                {signedIn ? (
                  <button type="button" className="btn primary" onClick={onFinish}>
                    开始使用
                  </button>
                ) : (
                  <button type="button" className="btn primary" onClick={onGoLogin}>
                    去登录 Telegram
                  </button>
                )}
              </>
            ) : (
              <button type="button" className="btn primary" onClick={() => setStep((s) => s + 1)}>
                下一步
              </button>
            )}
          </div>
        </footer>
      </div>
    </div>
  );
}
