//! Internationalization (i18n) infrastructure supporting Brazilian Portuguese (`pt-BR`),
//! English (`en-US`), and Simplified Chinese (`zh-CN`).

use serde::{Deserialize, Serialize};

/// Supported UI languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    PtBr,
    EnUs,
    ZhCn,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::PtBr, Self::EnUs, Self::ZhCn];

    pub fn code(self) -> &'static str {
        match self {
            Self::PtBr => "pt-BR",
            Self::EnUs => "en-US",
            Self::ZhCn => "zh-CN",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code.trim().to_ascii_lowercase().as_str() {
            "en" | "en-us" | "en_us" => Self::EnUs,
            "zh" | "zh-cn" | "zh_cn" | "zh-hans" | "zh-hans-cn" => Self::ZhCn,
            _ => Self::PtBr,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::PtBr => "🇧🇷 Português (Brasil)",
            Self::EnUs => "🇺🇸 English (United States)",
            Self::ZhCn => "🇨🇳 简体中文 (Chinese Simplified)",
        }
    }
}

/// Centralized translation catalog accessed via `I18n::new(lang)`.
#[derive(Debug, Clone, Copy)]
pub struct I18n {
    pub lang: Language,
}

impl I18n {
    pub const fn new(lang: Language) -> Self {
        Self { lang }
    }

    /// Selects the localized string across all three supported languages.
    /// Exhaustive matching guarantees every UI message has a `pt-BR`, `en-US`, and `zh-CN` entry.
    #[inline]
    pub const fn tr(&self, pt: &'static str, en: &'static str, zh: &'static str) -> &'static str {
        match self.lang {
            Language::PtBr => pt,
            Language::EnUs => en,
            Language::ZhCn => zh,
        }
    }

    // --- Navigation / Sidebar ---
    pub const fn app_tagline(&self) -> &'static str {
        self.tr(
            "Gerenciador Universal de Atualizações",
            "Universal Software Update Manager",
            "通用软件更新管理器",
        )
    }

    pub const fn nav_overview(&self) -> &'static str {
        self.tr("Visão Geral", "Overview", "概览")
    }
    pub const fn nav_applications(&self) -> &'static str {
        self.tr("Aplicativos", "Applications", "应用程序")
    }
    pub const fn nav_updates(&self) -> &'static str {
        self.tr("Atualizações", "Updates", "更新中心")
    }
    pub const fn nav_history(&self) -> &'static str {
        self.tr("Histórico", "History", "历史记录")
    }
    pub const fn nav_settings(&self) -> &'static str {
        self.tr("Configurações", "Settings", "设置")
    }
    pub const fn nav_about(&self) -> &'static str {
        self.tr("Sobre", "About", "关于")
    }

    // --- Common actions ---
    pub const fn check_for_updates(&self) -> &'static str {
        self.tr("Verificar Atualizações", "Check for Updates", "检查更新")
    }
    pub const fn checking(&self) -> &'static str {
        self.tr("Verificando...", "Checking...", "正在检查...")
    }
    pub const fn update(&self) -> &'static str {
        self.tr("Atualizar", "Update", "更新")
    }
    pub const fn updating(&self) -> &'static str {
        self.tr("Atualizando...", "Updating...", "正在更新...")
    }
    pub const fn update_selected(&self) -> &'static str {
        self.tr("Atualizar Selecionados", "Update Selected", "更新所选")
    }
    pub const fn update_all(&self) -> &'static str {
        self.tr("Atualizar Todos", "Update All", "全部更新")
    }
    pub const fn cancel(&self) -> &'static str {
        self.tr("Cancelar", "Cancel", "取消")
    }
    pub const fn confirm(&self) -> &'static str {
        self.tr("Confirmar", "Confirm", "确认")
    }
    pub const fn close(&self) -> &'static str {
        self.tr("Fechar", "Close", "关闭")
    }
    pub const fn save(&self) -> &'static str {
        self.tr("Salvar", "Save", "保存")
    }
    pub const fn reset_defaults(&self) -> &'static str {
        self.tr("Restaurar Padrões", "Reset Defaults", "恢复默认")
    }
    pub const fn browse(&self) -> &'static str {
        self.tr("Selecionar Pasta", "Browse Folder", "选择文件夹")
    }
    pub const fn open_folder(&self) -> &'static str {
        self.tr("Abrir Localização", "Open Location", "打开安装位置")
    }
    pub const fn open_logs(&self) -> &'static str {
        self.tr("Abrir Pasta de Logs", "Open Logs Folder", "打开日志文件夹")
    }
    pub const fn uninstall(&self) -> &'static str {
        self.tr("Desinstalar", "Uninstall", "卸载")
    }
    pub const fn ignore(&self) -> &'static str {
        self.tr("Ignorar", "Ignore", "忽略")
    }
    pub const fn unignore(&self) -> &'static str {
        self.tr("Restaurar", "Unignore", "取消忽略")
    }
    pub const fn retry(&self) -> &'static str {
        self.tr("Tentar Novamente", "Retry", "重试")
    }
    pub const fn details(&self) -> &'static str {
        self.tr("Detalhes", "Details", "详情")
    }
    pub const fn clear_filters(&self) -> &'static str {
        self.tr("Limpar Filtros", "Clear Filters", "清除筛选")
    }

    // --- Dashboard / Overview ---
    pub const fn dashboard_title(&self) -> &'static str {
        self.tr("Visão Geral do Sistema", "System Overview", "系统概览")
    }
    pub const fn dashboard_subtitle(&self) -> &'static str {
        self.tr(
            "Acompanhe seus aplicativos instalados e mantenha seu Windows sempre atualizado.",
            "Track installed software and keep your Windows system securely up to date.",
            "管理已安装的应用程序，让您的 Windows 系统始终保持安全与最新状态。",
        )
    }
    pub const fn stat_total_apps(&self) -> &'static str {
        self.tr(
            "Aplicativos Detectados",
            "Detected Applications",
            "已检测应用",
        )
    }
    pub const fn stat_available_updates(&self) -> &'static str {
        self.tr("Atualizações Disponíveis", "Available Updates", "可用更新")
    }
    pub const fn stat_up_to_date(&self) -> &'static str {
        self.tr("Atualizados", "Up to Date", "已是最新")
    }
    pub const fn stat_ignored(&self) -> &'static str {
        self.tr("Ignorados", "Ignored", "已忽略")
    }
    pub const fn last_check(&self) -> &'static str {
        self.tr("Última verificação", "Last check", "上次检查")
    }
    pub const fn next_auto_check(&self) -> &'static str {
        self.tr(
            "Próxima verificação automática",
            "Next automatic check",
            "下次自动检查",
        )
    }
    pub const fn never(&self) -> &'static str {
        self.tr("Nunca", "Never", "从未")
    }
    pub const fn disabled(&self) -> &'static str {
        self.tr("Desativada", "Disabled", "已禁用")
    }
    pub const fn pending_updates_section(&self) -> &'static str {
        self.tr("Atualizações Pendentes", "Pending Updates", "待处理更新")
    }
    pub const fn view_all_updates(&self) -> &'static str {
        self.tr(
            "Ver Todas na Central",
            "View All in Updates Center",
            "在更新中心查看全部",
        )
    }
    pub const fn all_up_to_date_title(&self) -> &'static str {
        self.tr(
            "Tudo atualizado!",
            "Everything is up to date!",
            "所有应用均已是最新！",
        )
    }
    pub const fn all_up_to_date_desc(&self) -> &'static str {
        self.tr(
            "Nenhuma atualização pendente encontrada. Clique em \"Verificar Atualizações\" para uma nova análise.",
            "No pending updates found. Click \"Check for Updates\" to run a fresh scan.",
            "未发现待处理的更新。点击“检查更新”以重新扫描。",
        )
    }
    pub const fn winget_status(&self) -> &'static str {
        self.tr("Motor WinGet", "WinGet Engine", "WinGet 引擎")
    }
    pub const fn winget_ready(&self) -> &'static str {
        self.tr("Operacional", "Operational", "运行正常")
    }
    pub const fn winget_missing(&self) -> &'static str {
        self.tr("Indisponível", "Unavailable", "不可用")
    }
    pub const fn winget_missing_banner(&self) -> &'static str {
        self.tr(
            "WinGet (Windows Package Manager) não foi detectado. Instale o \"Instalador de Aplicativo\" pela Microsoft Store para habilitar atualizações automáticas.",
            "WinGet (Windows Package Manager) was not detected. Install \"App Installer\" from the Microsoft Store to enable automated updates.",
            "未检测到 WinGet（Windows 程序包管理器）。请从 Microsoft Store 安装“应用安装程序”以启用自动更新功能。",
        )
    }

    // --- Applications page ---
    pub const fn apps_title(&self) -> &'static str {
        self.tr(
            "Aplicativos Instalados",
            "Installed Applications",
            "已安装的应用程序",
        )
    }
    pub const fn apps_subtitle(&self) -> &'static str {
        self.tr(
            "Inventário unificado do Registro do Windows e WinGet, sem duplicatas.",
            "Unified inventory from Windows Registry and WinGet, deduplicated automatically.",
            "整合 Windows 注册表与 WinGet 的统一应用清单，自动去除重复项。",
        )
    }
    pub const fn search_placeholder(&self) -> &'static str {
        self.tr(
            "Pesquisar por nome, fabricante ou pacote...",
            "Search by name, publisher, or package ID...",
            "按名称、发布者或包 ID 搜索...",
        )
    }
    pub const fn filter_category(&self) -> &'static str {
        self.tr("Categoria", "Category", "分类")
    }
    pub const fn all_categories(&self) -> &'static str {
        self.tr("Todas as Categorias", "All Categories", "全部分类")
    }
    pub const fn sort_label(&self) -> &'static str {
        self.tr("Ordenar", "Sort", "排序")
    }
    pub const fn sort_name_asc(&self) -> &'static str {
        self.tr("Nome (A → Z)", "Name (A → Z)", "名称 (A → Z)")
    }
    pub const fn sort_name_desc(&self) -> &'static str {
        self.tr("Nome (Z → A)", "Name (Z → A)", "名称 (Z → A)")
    }
    pub const fn sort_source(&self) -> &'static str {
        self.tr("Origem", "Source", "来源")
    }
    pub const fn col_program(&self) -> &'static str {
        self.tr("Programa", "Program", "程序")
    }
    pub const fn col_installed(&self) -> &'static str {
        self.tr("Versão Instalada", "Installed Version", "已安装版本")
    }
    pub const fn col_available(&self) -> &'static str {
        self.tr("Nova Versão", "Available Version", "可用版本")
    }
    pub const fn col_source(&self) -> &'static str {
        self.tr("Origem", "Source", "来源")
    }
    pub const fn col_status(&self) -> &'static str {
        self.tr("Status", "Status", "状态")
    }
    pub const fn col_actions(&self) -> &'static str {
        self.tr("Ações", "Actions", "操作")
    }
    pub const fn col_date(&self) -> &'static str {
        self.tr("Data", "Date", "日期")
    }
    pub const fn uninstall_confirm_title(&self) -> &'static str {
        self.tr(
            "Confirmar Desinstalação",
            "Confirm Uninstallation",
            "确认卸载",
        )
    }
    pub const fn uninstall_confirm_body(&self) -> &'static str {
        self.tr(
            "Deseja iniciar o desinstalador oficial deste aplicativo? O processo respeitará as permissões do Windows.",
            "Do you want to launch the official uninstaller for this application? Windows security prompts will be respected.",
            "确定要启动该应用程序的官方卸载程序吗？卸载过程将遵守 Windows 安全权限提示。",
        )
    }
    pub const fn no_apps_found(&self) -> &'static str {
        self.tr(
            "Nenhum aplicativo corresponde aos filtros atuais.",
            "No applications match the current filters.",
            "没有符合当前筛选条件的应用程序。",
        )
    }
    pub const fn show_ignored(&self) -> &'static str {
        self.tr("Mostrar Ignorados", "Show Ignored", "显示已忽略")
    }

    // --- Updates Center ---
    pub const fn updates_title(&self) -> &'static str {
        self.tr("Central de Atualizações", "Updates Center", "更新中心")
    }
    pub const fn updates_subtitle(&self) -> &'static str {
        self.tr(
            "Selecione aplicativos para atualizar individualmente ou em lote com verificação pós-instalação.",
            "Select applications to update individually or in batch with post-install verification.",
            "选择需要单个或批量更新的应用程序，更新完成后将自动验证安装版本。",
        )
    }
    pub const fn select_all(&self) -> &'static str {
        self.tr("Selecionar Todos", "Select All", "全选")
    }
    pub const fn deselect_all(&self) -> &'static str {
        self.tr("Limpar Seleção", "Clear Selection", "取消全选")
    }
    pub const fn active_operations(&self) -> &'static str {
        self.tr("Operações Ativas", "Active Operations", "进行中的任务")
    }
    pub const fn view_log(&self) -> &'static str {
        self.tr("Ver Log", "View Log", "查看日志")
    }
    pub const fn hide_log(&self) -> &'static str {
        self.tr("Ocultar Log", "Hide Log", "隐藏日志")
    }

    // --- Update Statuses ---
    pub const fn status_idle(&self) -> &'static str {
        self.tr("Disponível", "Available", "可更新")
    }
    pub const fn status_queued(&self) -> &'static str {
        self.tr("Na fila", "Queued", "排队中")
    }
    pub const fn status_downloading(&self) -> &'static str {
        self.tr("Baixando", "Downloading", "正在下载")
    }
    pub const fn status_installing(&self) -> &'static str {
        self.tr("Instalando", "Installing", "正在安装")
    }
    pub const fn status_verifying(&self) -> &'static str {
        self.tr("Verificando", "Verifying", "正在验证")
    }
    pub const fn status_completed(&self) -> &'static str {
        self.tr("Concluída", "Completed", "已完成")
    }
    pub const fn status_already_up_to_date(&self) -> &'static str {
        self.tr("Já atualizado", "Already Up to Date", "已是最新")
    }
    pub const fn status_failed(&self) -> &'static str {
        self.tr("Falhou", "Failed", "失败")
    }
    pub const fn status_cancelled(&self) -> &'static str {
        self.tr("Cancelada", "Cancelled", "已取消")
    }

    // --- History ---
    pub const fn history_title(&self) -> &'static str {
        self.tr("Histórico de Atualizações", "Update History", "更新历史")
    }
    pub const fn history_subtitle(&self) -> &'static str {
        self.tr(
            "Registro auditável de todas as atualizações e verificações realizadas.",
            "Auditable log of all performed updates and system scans.",
            "完整记录所有已执行的软件更新与系统扫描日志。",
        )
    }
    pub const fn tab_update_history(&self) -> &'static str {
        self.tr("Atualizações", "Updates", "更新记录")
    }
    pub const fn tab_scan_history(&self) -> &'static str {
        self.tr("Verificações", "Scans", "扫描记录")
    }
    pub const fn filter_all(&self) -> &'static str {
        self.tr("Todos", "All", "全部")
    }
    pub const fn filter_success(&self) -> &'static str {
        self.tr("Sucesso", "Success", "成功")
    }
    pub const fn filter_failed(&self) -> &'static str {
        self.tr("Erros", "Errors", "失败")
    }
    pub const fn empty_history(&self) -> &'static str {
        self.tr(
            "Nenhuma atualização registrada até o momento.",
            "No update operations recorded yet.",
            "暂无更新记录。",
        )
    }
    pub const fn empty_scans(&self) -> &'static str {
        self.tr(
            "Nenhuma verificação registrada até o momento.",
            "No scans recorded yet.",
            "暂无扫描记录。",
        )
    }

    // --- Settings ---
    pub const fn settings_title(&self) -> &'static str {
        self.tr("Configurações", "Settings", "设置")
    }
    pub const fn settings_subtitle(&self) -> &'static str {
        self.tr(
            "Personalize aparência, desempenho, verificações automáticas, notificações, atualizações em lote e armazenamento.",
            "Customize appearance, performance, automatic checks, notifications, batch updates, and storage.",
            "自定义界面外观、性能控制、自动检查、系统通知、批量更新及数据存储路径。",
        )
    }
    pub const fn sec_appearance(&self) -> &'static str {
        self.tr("Aparência e Idioma", "Appearance & Language", "外观与语言")
    }
    pub const fn sec_performance(&self) -> &'static str {
        self.tr("Desempenho", "Performance", "性能")
    }
    pub const fn sec_performance_subtitle(&self) -> &'static str {
        self.tr(
            "Ajuste os recursos visuais e animações da versão 1.2.0 para equilibrar fluidez com menor uso de RAM, CPU e GPU.",
            "Tune v1.2.0 visual effects and animations to balance fluidity with lower RAM, CPU, and GPU usage.",
            "调整 1.2.0 版本的视觉效果与动效，在界面流畅度与内存、CPU、GPU 占用之间取得平衡。",
        )
    }
    pub const fn perf_mode_label(&self) -> &'static str {
        self.tr("Modo", "Mode", "模式")
    }
    pub const fn perf_mode_full(&self) -> &'static str {
        self.tr("Completo", "Full", "完整")
    }
    pub const fn perf_mode_full_desc(&self) -> &'static str {
        self.tr(
            "Todos os recursos ativados.",
            "All features enabled.",
            "启用所有视觉与动效功能。",
        )
    }
    pub const fn perf_mode_balanced(&self) -> &'static str {
        self.tr("Equilibrado", "Balanced", "均衡")
    }
    pub const fn perf_mode_balanced_desc(&self) -> &'static str {
        self.tr(
            "Desativa recursos secundários mais pesados.",
            "Disables heavier secondary effects.",
            "关闭较重的次要视觉效果。",
        )
    }
    pub const fn perf_mode_performance(&self) -> &'static str {
        self.tr("Desempenho", "Performance", "性能")
    }
    pub const fn perf_mode_performance_desc(&self) -> &'static str {
        self.tr(
            "Prioriza fluidez e menor consumo de recursos.",
            "Prioritizes fluidity and lower resource usage.",
            "优先保证流畅度与更低资源消耗。",
        )
    }
    pub const fn perf_mode_custom(&self) -> &'static str {
        self.tr("Personalizado", "Custom", "自定义")
    }
    pub const fn perf_features_heading(&self) -> &'static str {
        self.tr(
            "RECURSOS DA VERSÃO 1.2.0",
            "VERSION 1.2.0 FEATURES",
            "1.2.0 版本功能控制",
        )
    }
    pub const fn perf_impact_high(&self) -> &'static str {
        self.tr("Impacto: Alto", "Impact: High", "影响：高")
    }
    pub const fn perf_impact_medium(&self) -> &'static str {
        self.tr("Impacto: Médio", "Impact: Medium", "影响：中")
    }
    pub const fn perf_impact_low(&self) -> &'static str {
        self.tr("Impacto: Baixo", "Impact: Low", "影响：低")
    }
    pub const fn perf_requires_gpu_backdrop(&self) -> &'static str {
        self.tr(
            "Requer o Fundo ambiente GPU ativado.",
            "Requires GPU Ambient Backdrop enabled.",
            "需要启用 GPU 环境背景。",
        )
    }
    pub const fn perf_os_reduced_motion_note(&self) -> &'static str {
        self.tr(
            "Os efeitos de animação estão desativados no Windows; o movimento permanece reduzido automaticamente.",
            "Animation effects are disabled in Windows settings; motion remains automatically reduced.",
            "Windows 系统已关闭动画效果，界面动效将自动保持精简。",
        )
    }
    pub const fn perf_feat_gpu_backdrop(&self) -> &'static str {
        self.tr(
            "Fundo ambiente GPU (WGSL)",
            "GPU Ambient Backdrop (WGSL)",
            "GPU 环境背景（WGSL）",
        )
    }
    pub const fn perf_feat_gpu_backdrop_desc(&self) -> &'static str {
        self.tr(
            "Shader de gradientes atmosféricos e iluminação do painel principal.",
            "Fullscreen shader with atmospheric gradients and ambient lighting.",
            "全屏着色器，提供渐变氛围背景与环境光照效果。",
        )
    }
    pub const fn perf_feat_particles(&self) -> &'static str {
        self.tr(
            "Partículas de fundo (GPU)",
            "Background Particles (GPU)",
            "GPU 背景粒子",
        )
    }
    pub const fn perf_feat_particles_desc(&self) -> &'static str {
        self.tr(
            "Camadas procedurais de partículas sutis em movimento no plano de fundo.",
            "Procedural layers of softly drifting particles across the canvas.",
            "在背景中渲染柔和漂浮的程序化微光粒子层。",
        )
    }
    pub const fn perf_feat_pointer_light(&self) -> &'static str {
        self.tr(
            "Iluminação reativa ao cursor",
            "Pointer Ambient Glow",
            "光标跟随环境光",
        )
    }
    pub const fn perf_feat_pointer_light_desc(&self) -> &'static str {
        self.tr(
            "Halo luminoso suave que acompanha o ponteiro do mouse pela janela.",
            "Soft ambient light halo smoothly tracking the mouse cursor.",
            "随鼠标指针在窗口中平滑移动的柔和环境光晕。",
        )
    }
    pub const fn perf_feat_page_transitions(&self) -> &'static str {
        self.tr(
            "Transições de página e modais",
            "Page & Modal Transitions",
            "页面与弹窗过渡动画",
        )
    }
    pub const fn perf_feat_page_transitions_desc(&self) -> &'static str {
        self.tr(
            "Deslizamento e fade ao trocar telas, abrir modais, avisos e alternar tema.",
            "Slide and fade transitions for pages, modals, toasts, and theme switches.",
            "切换页面、弹窗、通知条及主题时的平滑滑动与淡入淡出。",
        )
    }
    pub const fn perf_feat_microinteractions(&self) -> &'static str {
        self.tr(
            "Microinterações e física de molas",
            "Spring Microinteractions",
            "弹簧微交互动效",
        )
    }
    pub const fn perf_feat_microinteractions_desc(&self) -> &'static str {
        self.tr(
            "Animações por mola em botões, interruptores, abas, badges e indicador lateral.",
            "Spring animations on buttons, toggles, tabs, badges, and sidebar indicator.",
            "按钮、开关、标签页、徽章和侧边栏指示条的弹簧物理动效。",
        )
    }
    pub const fn perf_feat_card_shadows(&self) -> &'static str {
        self.tr(
            "Sombras dinâmicas e elevação de cards",
            "Dynamic Card Shadows & Elevation",
            "卡片动态阴影与悬浮效果",
        )
    }
    pub const fn perf_feat_card_shadows_desc(&self) -> &'static str {
        self.tr(
            "Sombras suaves e micro-escala ao passar o mouse sobre cards e modais.",
            "Soft dynamic shadows and subtle hover elevation on cards and modals.",
            "悬停卡片与弹窗时渲染动态柔和阴影与轻微浮起缩放。",
        )
    }
    pub const fn perf_feat_activity_animations(&self) -> &'static str {
        self.tr(
            "Animações contínuas de atividade",
            "Continuous Activity Animations",
            "持续加载与活动动效",
        )
    }
    pub const fn perf_feat_activity_animations_desc(&self) -> &'static str {
        self.tr(
            "Anéis giratórios, brilho deslizante em barras de progresso e pulso de scan.",
            "Spinners, progress bar shimmer sweeps, and scanning status pulses.",
            "加载旋转环、进度条流光扫动与扫描脉冲指示效果。",
        )
    }
    pub const fn sec_automation(&self) -> &'static str {
        self.tr(
            "Verificação Automática e Inicialização",
            "Automatic Checks & Startup",
            "自动检查与开机启动",
        )
    }
    pub const fn sec_notifications(&self) -> &'static str {
        self.tr(
            "Notificações do Windows",
            "Windows Notifications",
            "Windows 通知",
        )
    }
    pub const fn sec_batch(&self) -> &'static str {
        self.tr(
            "Atualizações em Lote e Segurança",
            "Batch Updates & Security",
            "批量更新与安全",
        )
    }
    pub const fn sec_storage(&self) -> &'static str {
        self.tr(
            "Armazenamento e Logs",
            "Storage & Diagnostics",
            "存储与诊断日志",
        )
    }
    pub const fn sec_custom_sources(&self) -> &'static str {
        self.tr(
            "Fontes Personalizadas (HTTPS)",
            "Custom Metadata Sources (HTTPS)",
            "自定义元数据来源 (HTTPS)",
        )
    }
    pub const fn lbl_theme(&self) -> &'static str {
        self.tr("Tema da Interface", "Interface Theme", "界面主题")
    }
    pub const fn theme_dark(&self) -> &'static str {
        self.tr("Escuro", "Dark", "深色")
    }
    pub const fn theme_light(&self) -> &'static str {
        self.tr("Claro", "Light", "浅色")
    }
    pub const fn theme_system(&self) -> &'static str {
        self.tr("Sistema", "System", "跟随系统")
    }
    pub const fn lbl_language(&self) -> &'static str {
        self.tr("Idioma", "Language", "语言")
    }
    pub const fn lbl_auto_check(&self) -> &'static str {
        self.tr(
            "Verificar atualizações automaticamente em segundo plano",
            "Automatically check for updates in the background",
            "在后台自动检查更新",
        )
    }
    pub const fn lbl_check_interval(&self) -> &'static str {
        self.tr("Intervalo de verificação", "Check interval", "检查间隔")
    }
    pub const fn lbl_start_with_windows(&self) -> &'static str {
        self.tr(
            "Iniciar UpdateHub com o Windows",
            "Launch UpdateHub at Windows startup",
            "随 Windows 开机自动启动 UpdateHub",
        )
    }
    pub const fn lbl_notifications_master(&self) -> &'static str {
        self.tr(
            "Habilitar notificações nativas do Windows",
            "Enable native Windows notifications",
            "启用 Windows 原生通知",
        )
    }
    pub const fn lbl_notify_updates(&self) -> &'static str {
        self.tr(
            "Notificar quando novas atualizações forem encontradas",
            "Notify when new updates are available",
            "发现新版本更新时通知",
        )
    }
    pub const fn lbl_notify_scan(&self) -> &'static str {
        self.tr(
            "Notificar ao concluir uma verificação",
            "Notify when a scan completes",
            "扫描完成时通知",
        )
    }
    pub const fn lbl_notify_result(&self) -> &'static str {
        self.tr(
            "Notificar ao concluir ou falhar uma atualização",
            "Notify when an update succeeds or fails",
            "更新成功或失败时通知",
        )
    }
    pub const fn test_notification(&self) -> &'static str {
        self.tr("Testar Notificação", "Test Notification", "测试通知")
    }
    pub const fn lbl_batch_concurrency(&self) -> &'static str {
        self.tr(
            "Atualizações simultâneas máximas",
            "Max concurrent updates",
            "最大并发更新数",
        )
    }
    pub const fn lbl_batch_concurrency_hint(&self) -> &'static str {
        self.tr(
            "Recomendado: 1 (evita conflitos de bloqueio do Windows Installer / MSI durante instalações).",
            "Recommended: 1 (avoids Windows Installer / MSI mutex conflicts during installs).",
            "建议设为 1（可避免安装期间发生 Windows Installer / MSI 互斥锁冲突）。",
        )
    }
    pub const fn lbl_silent_installers(&self) -> &'static str {
        self.tr(
            "Usar modo não-interativo do WinGet quando suportado (--disable-interactivity)",
            "Use WinGet non-interactive mode when supported (--disable-interactivity)",
            "支持时使用 WinGet 非交互模式 (--disable-interactivity)",
        )
    }
    pub const fn lbl_log_level(&self) -> &'static str {
        self.tr(
            "Nível de detalhe dos logs",
            "Logging verbosity",
            "日志详细级别",
        )
    }
    pub const fn lbl_storage_dir(&self) -> &'static str {
        self.tr(
            "Diretório de armazenamento (SQLite e Logs)",
            "Storage directory (SQLite & Logs)",
            "数据存储目录（SQLite 数据库与日志）",
        )
    }
    pub const fn settings_saved_msg(&self) -> &'static str {
        self.tr(
            "Configurações salvas com sucesso.",
            "Settings saved successfully.",
            "设置已成功保存。",
        )
    }

    // --- About ---
    pub const fn about_title(&self) -> &'static str {
        self.tr("Sobre o UpdateHub", "About UpdateHub", "关于 UpdateHub")
    }
    pub const fn about_desc(&self) -> &'static str {
        self.tr(
            "Gerenciador universal de atualizações de software para Windows, escrito 100% em Rust nativo com renderização acelerada por GPU (egui + wgpu), persistência SQLite e integração direta com Windows APIs e WinGet.",
            "Universal software update manager for Windows, built 100% in native Rust with GPU-accelerated rendering (egui + wgpu), SQLite persistence, and direct Windows API & WinGet integration.",
            "专为 Windows 打造的通用软件更新管理器，100% 采用原生 Rust 编写，支持 GPU 硬件加速渲染（egui + wgpu）、SQLite 本地持久化，并直接集成 Windows API 与 WinGet。",
        )
    }
    pub const fn about_architecture(&self) -> &'static str {
        self.tr(
            "Arquitetura e Stack",
            "Architecture & Stack",
            "架构与技术栈",
        )
    }
    pub const fn about_security(&self) -> &'static str {
        self.tr("Princípios de Segurança", "Security Principles", "安全原则")
    }
    pub const fn about_security_body(&self) -> &'static str {
        self.tr(
            "• Validação estrita de identificadores de pacotes antes de invocar o WinGet.\n• Nenhuma execução de comandos arbitrários ou binários de fontes desconhecidas.\n• Assinaturas digitais e prompts UAC do Windows são sempre preservados.\n• Validação pós-atualização da versão realmente instalada.",
            "• Strict package identifier validation before invoking WinGet.\n• Zero execution of arbitrary external commands or untrusted executables.\n• Windows digital signatures and UAC security prompts are always preserved.\n• Post-update verification of the actually installed version.",
            "• 调用 WinGet 前对程序包标识符进行严格白名单校验。\n• 绝不执行任意外部命令或下载来源不明的可执行文件。\n• 始终保留 Windows 数字签名校验与 UAC 安全权限提示。\n• 更新完成后自动核验实际安装的版本号。",
        )
    }

    // --- Self-Updater (UpdateHub Own Updater) ---
    pub const fn self_update_title(&self) -> &'static str {
        self.tr(
            "Atualização do UpdateHub",
            "UpdateHub Self-Update",
            "UpdateHub 自身更新",
        )
    }
    pub const fn self_update_subtitle(&self) -> &'static str {
        self.tr(
            "Verifique e instale novas versões oficiais do próprio UpdateHub via GitHub Releases.",
            "Check for and install official UpdateHub releases directly from GitHub Releases.",
            "直接从 GitHub Releases 检查并安装 UpdateHub 的官方新版本。",
        )
    }
    pub const fn self_update_current_version(&self) -> &'static str {
        self.tr("Versão atual", "Current version", "当前版本")
    }
    pub const fn self_update_new_version(&self) -> &'static str {
        self.tr("Nova versão", "New version", "新版本")
    }
    pub const fn self_update_log_heading(&self) -> &'static str {
        self.tr("UPDATE LOG", "UPDATE LOG", "更新日志")
    }
    pub const fn self_update_check_now(&self) -> &'static str {
        self.tr("Verificar atualização", "Check for update", "检查更新")
    }
    pub const fn self_update_checking(&self) -> &'static str {
        self.tr(
            "Consultando GitHub Releases...",
            "Checking GitHub Releases...",
            "正在查询 GitHub Releases...",
        )
    }
    pub const fn self_update_up_to_date(&self) -> &'static str {
        self.tr(
            "O UpdateHub já está na versão mais recente disponível para este canal.",
            "UpdateHub is already on the latest version available for this channel.",
            "UpdateHub 已是当前频道的最新版本。",
        )
    }
    pub const fn self_update_download_install(&self) -> &'static str {
        self.tr("Baixar e Instalar", "Download & Install", "下载并安装")
    }
    pub const fn self_update_verifying(&self) -> &'static str {
        self.tr(
            "Validando integridade SHA-256 do pacote...",
            "Validating SHA-256 package integrity...",
            "正在校验安装包的 SHA-256 完整性...",
        )
    }
    pub const fn self_update_ready_title(&self) -> &'static str {
        self.tr(
            "Atualização verificada e pronta para aplicar.",
            "Update verified and ready to apply.",
            "更新包已校验完成，准备应用。",
        )
    }
    pub const fn self_update_apply_restart(&self) -> &'static str {
        self.tr("Aplicar e Reiniciar", "Apply & Restart", "应用并重启")
    }
    pub const fn self_update_open_release(&self) -> &'static str {
        self.tr("Abrir no GitHub", "Open on GitHub", "在 GitHub 查看")
    }
    pub const fn sec_self_updater(&self) -> &'static str {
        self.tr(
            "Atualizador do UpdateHub",
            "UpdateHub Self-Updater",
            "UpdateHub 自身更新器",
        )
    }
    pub const fn lbl_experimental_channel(&self) -> &'static str {
        self.tr(
            "Canal Experimental (Pré-lançamentos)",
            "Experimental Channel (Pre-releases)",
            "实验性频道（预发布版）",
        )
    }
    pub const fn lbl_experimental_channel_hint(&self) -> &'static str {
        self.tr(
            "Ao ativar, consulta imediatamente pré-lançamentos (pre-releases) no GitHub Releases para testar novidades antes da versão estável.",
            "When enabled, immediately checks GitHub pre-releases so you can test upcoming updates ahead of stable.",
            "启用后将立即检查 GitHub 预发布版本，让您抢先体验正式版之前的新功能。",
        )
    }
    pub const fn lbl_self_update_repo(&self) -> &'static str {
        self.tr(
            "Repositório GitHub (owner/repo)",
            "GitHub Repository (owner/repo)",
            "GitHub 仓库（所有者/仓库名）",
        )
    }
    pub const fn self_update_banner_available(&self) -> &'static str {
        self.tr(
            "Nova versão do UpdateHub disponível",
            "New UpdateHub version available",
            "发现 UpdateHub 新版本",
        )
    }
    pub const fn self_update_view_details(&self) -> &'static str {
        self.tr("Ver atualização", "View update", "查看更新")
    }
    pub const fn self_update_simulate(&self) -> &'static str {
        self.tr("Simular 1.1.1", "Simulate 1.1.1", "模拟 1.1.1")
    }
    pub const fn self_update_modal_title(&self) -> &'static str {
        self.tr(
            "Nova atualização do UpdateHub",
            "New UpdateHub Update",
            "发现 UpdateHub 新更新",
        )
    }
    pub const fn self_update_channel_label(&self) -> &'static str {
        self.tr("Canal", "Channel", "更新频道")
    }
    pub const fn self_update_later(&self) -> &'static str {
        self.tr("Mais tarde", "Later", "稍后提醒")
    }
    pub const fn channel_experimental_badge(&self) -> &'static str {
        self.tr("EXPERIMENTAL", "EXPERIMENTAL", "实验版")
    }
    pub const fn channel_stable_badge(&self) -> &'static str {
        self.tr("ESTÁVEL", "STABLE", "稳定版")
    }
    pub const fn channel_experimental_label(&self) -> &'static str {
        self.tr("Experimental", "Experimental", "实验版")
    }

    /// Formats a UTC timestamp in the user's local timezone using locale-appropriate conventions.
    pub fn format_local_datetime(&self, dt: chrono::DateTime<chrono::Utc>) -> String {
        let local = dt.with_timezone(&chrono::Local);
        match self.lang {
            Language::PtBr => local.format("%d/%m/%Y %H:%M").to_string(),
            Language::EnUs => local.format("%b %d, %Y %I:%M %p").to_string(),
            Language::ZhCn => local.format("%Y年%m月%d日 %H:%M").to_string(),
        }
    }

    /// Returns a localized display string for version fields (translating `"Unknown"` cleanly).
    pub fn display_version<'a>(&self, raw: &'a str) -> &'a str {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("unknown")
            || trimmed.eq_ignore_ascii_case("desconhecida")
            || trimmed == "未知"
        {
            self.tr("Desconhecida", "Unknown", "未知")
        } else {
            trimmed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_defaults_display_names_and_codes() {
        assert_eq!(Language::default(), Language::PtBr);
        assert_eq!(Language::ALL.len(), 3);
        assert_eq!(Language::PtBr.code(), "pt-BR");
        assert_eq!(Language::EnUs.code(), "en-US");
        assert_eq!(Language::ZhCn.code(), "zh-CN");
        assert_eq!(Language::from_code("en-US"), Language::EnUs);
        assert_eq!(Language::from_code("pt-BR"), Language::PtBr);
        assert_eq!(Language::from_code("zh-CN"), Language::ZhCn);
        assert_eq!(Language::from_code("zh_cn"), Language::ZhCn);
        assert_eq!(Language::from_code("zh-Hans"), Language::ZhCn);
        assert_eq!(Language::from_code("unknown"), Language::PtBr);
        assert_eq!(Language::PtBr.display_name(), "🇧🇷 Português (Brasil)");
        assert_eq!(Language::EnUs.display_name(), "🇺🇸 English (United States)");
        assert_eq!(
            Language::ZhCn.display_name(),
            "🇨🇳 简体中文 (Chinese Simplified)"
        );
    }

    #[test]
    fn english_and_chinese_catalogs_are_clean_and_complete() {
        let en = I18n::new(Language::EnUs);
        let zh = I18n::new(Language::ZhCn);

        let en_samples = [
            en.app_tagline(),
            en.nav_overview(),
            en.nav_applications(),
            en.nav_updates(),
            en.nav_history(),
            en.nav_settings(),
            en.nav_about(),
            en.check_for_updates(),
            en.dashboard_title(),
            en.dashboard_subtitle(),
            en.apps_title(),
            en.apps_subtitle(),
            en.updates_title(),
            en.updates_subtitle(),
            en.history_title(),
            en.history_subtitle(),
            en.settings_title(),
            en.settings_subtitle(),
            en.sec_performance(),
            en.sec_performance_subtitle(),
            en.perf_mode_label(),
            en.perf_mode_full(),
            en.perf_mode_full_desc(),
            en.perf_mode_balanced(),
            en.perf_mode_balanced_desc(),
            en.perf_mode_performance(),
            en.perf_mode_performance_desc(),
            en.perf_mode_custom(),
            en.perf_features_heading(),
            en.perf_impact_high(),
            en.perf_impact_medium(),
            en.perf_impact_low(),
            en.perf_requires_gpu_backdrop(),
            en.perf_os_reduced_motion_note(),
            en.perf_feat_gpu_backdrop(),
            en.perf_feat_gpu_backdrop_desc(),
            en.perf_feat_particles(),
            en.perf_feat_particles_desc(),
            en.perf_feat_pointer_light(),
            en.perf_feat_pointer_light_desc(),
            en.perf_feat_page_transitions(),
            en.perf_feat_page_transitions_desc(),
            en.perf_feat_microinteractions(),
            en.perf_feat_microinteractions_desc(),
            en.perf_feat_card_shadows(),
            en.perf_feat_card_shadows_desc(),
            en.perf_feat_activity_animations(),
            en.perf_feat_activity_animations_desc(),
            en.about_title(),
            en.about_desc(),
            en.about_security_body(),
            en.self_update_title(),
            en.self_update_subtitle(),
            en.self_update_modal_title(),
            en.self_update_channel_label(),
            en.self_update_later(),
            en.self_update_simulate(),
            en.lbl_experimental_channel(),
            en.lbl_experimental_channel_hint(),
            en.display_version("Unknown"),
            en.display_version("Desconhecida"),
        ];

        for text in en_samples {
            assert!(!text.is_empty());
            assert!(
                !text.chars().any(|c| matches!(
                    c,
                    'á' | 'à' | 'â' | 'ã' | 'é' | 'ê' | 'í' | 'ó' | 'ô' | 'õ' | 'ú' | 'ç'
                )),
                "Unexpected Portuguese character in English translation: '{text}'"
            );
        }

        let zh_samples = [
            zh.app_tagline(),
            zh.nav_overview(),
            zh.nav_applications(),
            zh.nav_updates(),
            zh.nav_history(),
            zh.nav_settings(),
            zh.nav_about(),
            zh.check_for_updates(),
            zh.dashboard_title(),
            zh.dashboard_subtitle(),
            zh.apps_title(),
            zh.apps_subtitle(),
            zh.updates_title(),
            zh.updates_subtitle(),
            zh.history_title(),
            zh.history_subtitle(),
            zh.settings_title(),
            zh.settings_subtitle(),
            zh.sec_performance(),
            zh.sec_performance_subtitle(),
            zh.perf_mode_label(),
            zh.perf_mode_full(),
            zh.perf_mode_full_desc(),
            zh.perf_mode_balanced(),
            zh.perf_mode_balanced_desc(),
            zh.perf_mode_performance(),
            zh.perf_mode_performance_desc(),
            zh.perf_mode_custom(),
            zh.perf_features_heading(),
            zh.perf_impact_high(),
            zh.perf_impact_medium(),
            zh.perf_impact_low(),
            zh.perf_requires_gpu_backdrop(),
            zh.perf_os_reduced_motion_note(),
            zh.perf_feat_gpu_backdrop(),
            zh.perf_feat_gpu_backdrop_desc(),
            zh.perf_feat_particles(),
            zh.perf_feat_particles_desc(),
            zh.perf_feat_pointer_light(),
            zh.perf_feat_pointer_light_desc(),
            zh.perf_feat_page_transitions(),
            zh.perf_feat_page_transitions_desc(),
            zh.perf_feat_microinteractions(),
            zh.perf_feat_microinteractions_desc(),
            zh.perf_feat_card_shadows(),
            zh.perf_feat_card_shadows_desc(),
            zh.perf_feat_activity_animations(),
            zh.perf_feat_activity_animations_desc(),
            zh.about_title(),
            zh.about_desc(),
            zh.about_security_body(),
            zh.self_update_title(),
            zh.self_update_subtitle(),
            zh.self_update_log_heading(),
            zh.self_update_modal_title(),
            zh.self_update_channel_label(),
            zh.self_update_later(),
            zh.self_update_simulate(),
            zh.channel_experimental_badge(),
            zh.channel_stable_badge(),
            zh.lbl_experimental_channel(),
            zh.lbl_experimental_channel_hint(),
            zh.display_version("Unknown"),
            zh.display_version("Desconhecida"),
            zh.display_version("未知"),
        ];

        for text in zh_samples {
            assert!(!text.is_empty());
            assert!(
                text.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c)),
                "Expected Simplified Chinese CJK characters in zh-CN translation: '{text}'"
            );
            assert!(
                !text.chars().any(|c| matches!(
                    c,
                    'á' | 'à' | 'â' | 'ã' | 'é' | 'ê' | 'í' | 'ó' | 'ô' | 'õ' | 'ú' | 'ç'
                )),
                "Unexpected Portuguese character in Chinese translation: '{text}'"
            );
        }
    }
}
