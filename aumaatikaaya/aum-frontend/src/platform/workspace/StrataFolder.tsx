import { useRef, useEffect, type ComponentType } from "react";
import { motion, Variants } from "framer-motion";
import { ArrowLeft, ChevronRight, Folder, type LucideProps } from "lucide-react";
import { cn } from "@/shared/lib/utils";
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from "@/shared/ui/tooltip";

export interface StrataItem {
  id: string;
  label: string;
  icon?: ComponentType<LucideProps>;
  type: "folder" | "link";
  folderKind?: 'division' | 'section';
  parentDivisionId?: string;
  sectionId?: string;
  path?: string;
  description?: string;
  // Optional badge or status for items
  badge?: string;
  badgeColor?: string;
  /** Roadmap entries are visible but never navigate (no dead clicks). */
  disabled?: boolean;
  /** Disabled reason surfaced as tooltip / accessible label. */
  disabledReason?: string;
  action?: "filesystem" | "editor";
}

function StrataIcon({
  symbol: SymbolIcon, large, muted, folder,
}: {
  symbol: ComponentType<LucideProps>;
  large?: boolean;
  muted?: boolean;
  folder: boolean;
}) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "grid shrink-0 place-items-center rounded-[23%] bg-linear-to-b",
        large ? "h-[52px] w-[52px]" : "mb-2 h-9 w-9",
        muted
          ? "bg-muted text-muted-foreground ring-1 ring-inset ring-border"
          : [
              "text-white shadow-[inset_0_1px_1px_#ffffff59,0_2px_4px_#0000001a] transition-[filter] group-hover:brightness-110 group-focus-visible:brightness-110",
              folder ? "from-sky-500 to-blue-700" : "from-emerald-500 to-teal-700",
            ],
      )}
    >
      <SymbolIcon strokeWidth={large ? 1.8 : 2} className={large ? "h-7 w-7" : "h-5 w-5"} />
    </span>
  );
}

interface StrataFolderProps {
  title: string;
  icon?: ComponentType<LucideProps>;
  description?: string;
  items: StrataItem[];
  /** Entries below the divider: planned, no route yet. Rendered dimmed + disabled. */
  roadmapItems?: StrataItem[];
  roadmapTitle?: string;
  roadmapDescription?: string;
  onItemClick: (item: StrataItem) => void;
  onBack?: () => void;
  isRoot?: boolean;
  launcherMode?: boolean;
  tooltipBoundary?: HTMLElement | null;
  className?: string;
}

const containerVariants: Variants = {
  hidden: { opacity: 0 },
  visible: {
    opacity: 1,
    transition: {
      staggerChildren: 0.05,
    },
  },
  exit: {
    opacity: 0,
    transition: {
      duration: 0.2,
    },
  },
};

const itemVariants: Variants = {
  hidden: { opacity: 0, y: 10 },
  visible: {
    opacity: 1,
    y: 0,
    transition: { type: "spring" as const, stiffness: 300, damping: 24 },
  },
} as any;

function StrataCard({
  item,
  onItemClick,
  dimmed = false,
  launcherMode = false,
  tooltipBoundary,
}: {
  item: StrataItem;
  onItemClick: (item: StrataItem) => void;
  dimmed?: boolean;
  launcherMode?: boolean;
  tooltipBoundary?: HTMLElement | null;
}) {
  const ItemIcon = item.icon || Folder;
  const disabled = item.disabled === true;

  const button = (
    <motion.button
      variants={itemVariants}
      onClick={() => onItemClick(item)}
      disabled={disabled}
      aria-disabled={disabled}
      aria-label={launcherMode ? item.label : undefined}
      title={disabled ? (item.disabledReason || `${item.label} is planned and not yet available`) : undefined}
      className={cn(
        launcherMode
          ? "group relative z-0 flex min-h-28 flex-col items-center gap-2 rounded-2xl border border-transparent p-2 text-center outline-none transition-all hover:z-20 hover:bg-card/80 hover:shadow-md focus-visible:z-20 focus-visible:ring-2 focus-visible:ring-primary"
          : "group relative flex flex-col items-start text-left p-3 rounded-xl border transition-all duration-200 shadow-sm outline-none focus-visible:ring-2 focus-visible:ring-primary",
        !launcherMode && (disabled || dimmed)
          ? "bg-muted/40 border-dashed border-border text-muted-foreground opacity-75 cursor-not-allowed hover:shadow-none hover:-translate-y-0"
          : !launcherMode && "bg-card/40 hover:bg-card border-border/50 hover:border-primary/20 hover:shadow-md hover:-translate-y-0.5",
        launcherMode && (disabled || dimmed) && "text-muted-foreground opacity-75 cursor-not-allowed",
        launcherMode && !disabled && !dimmed && "hover:border-border/60",
      )}
    >
      <StrataIcon
        symbol={ItemIcon}
        large={launcherMode}
        muted={disabled || dimmed}
        folder={item.type === "folder" || Boolean(item.action)}
      />

      <div className={cn("space-y-1", launcherMode && "w-full")}>
        <div className={cn(
          "font-semibold transition-colors",
          launcherMode && "line-clamp-2 text-xs font-medium",
          disabled || dimmed ? "text-muted-foreground" : "text-foreground group-hover:text-primary",
        )}>
          {item.label}
        </div>
        {!launcherMode && item.description && (
          <div className="text-xs text-muted-foreground line-clamp-2">
            {item.description}
          </div>
        )}
      </div>

      {!launcherMode && item.type === "folder" && !disabled && (
        <ChevronRight className="absolute right-3 top-3 h-4 w-4 text-muted-foreground transition-transform group-hover:translate-x-0.5 group-hover:text-foreground" />
      )}

      {item.badge && (
        <div
          className={cn(
            "absolute rounded-full px-1.5 py-0.5 text-[10px] font-medium",
            launcherMode ? "right-1 top-1" : "right-3 top-3",
            item.badgeColor || "bg-muted text-muted-foreground",
          )}
        >
          {item.badge}
        </div>
      )}
    </motion.button>
  );

  if (!launcherMode || !item.description) return button;

  return (
    <Tooltip>
      <TooltipTrigger asChild>{button}</TooltipTrigger>
      <TooltipContent
        side="bottom"
        collisionBoundary={tooltipBoundary}
        collisionPadding={12}
        className="max-w-52 break-words border border-border bg-popover text-popover-foreground shadow-lg"
      >
        {item.description}
      </TooltipContent>
    </Tooltip>
  );
}

export function StrataFolder({
  title,
  icon: TitleIcon,
  description,
  items,
  roadmapItems = [],
  roadmapTitle = "In development — roadmap",
  roadmapDescription,
  onItemClick,
  onBack,
  isRoot = false,
  launcherMode = false,
  tooltipBoundary,
  className,
}: StrataFolderProps) {
  const containerRef = useRef<HTMLDivElement>(null);

  // Scroll to top on mount (when navigating into a new folder)
  useEffect(() => {
    if (containerRef.current) {
      containerRef.current.scrollTop = 0;
    }
  }, [items]);

  return (
    <TooltipProvider delayDuration={150}>
    <div
      className={cn("flex flex-col h-full bg-background", className)}
    >
      {!launcherMode && (
        <div className="flex-none p-6 pb-2">
          {!isRoot && onBack && (
            <button
              onClick={onBack}
              className="group flex items-center gap-2 text-sm font-medium text-muted-foreground hover:text-foreground mb-4 transition-colors"
            >
              <div className="p-1 rounded-full bg-muted/50 group-hover:bg-muted transition-colors">
                <ArrowLeft className="w-4 h-4" />
              </div>
              <span>Back</span>
            </button>
          )}

          <div className="flex items-start gap-4">
            {TitleIcon && (
              <StrataIcon symbol={TitleIcon} large folder />
            )}
            <div>
              <h2 className="text-2xl font-bold tracking-tight text-foreground">
                {title}
              </h2>
              {description && (
                <p className="text-sm text-muted-foreground mt-1">
                  {description}
                </p>
              )}
            </div>
          </div>
        </div>
      )}

      {/* Grid Content */}
      <motion.div
        ref={containerRef}
        variants={containerVariants}
        initial="hidden"
        animate="visible"
        exit="exit"
        className={cn(
          "flex-1 overflow-y-auto",
          launcherMode ? "p-4 sm:p-6" : "p-6 pt-4",
        )}
      >
        <div className="space-y-8">
          {items.length > 0 && (
            <section aria-label="Available now">
              {roadmapItems.length > 0 && (
                <div className="mb-3 px-1 text-xs font-semibold uppercase tracking-[0.18em] text-emerald-700 dark:text-emerald-300">
                  Available now
                </div>
              )}
              <div className={cn(
                "grid gap-3",
                launcherMode
                  ? "grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-8"
                  : "grid-cols-2 md:grid-cols-3 lg:grid-cols-5 xl:grid-cols-6",
              )}>
                {items.map((item) => (
                  <StrataCard
                    key={item.id}
                    item={item}
                    onItemClick={onItemClick}
                    launcherMode={launcherMode}
                    tooltipBoundary={tooltipBoundary}
                  />
                ))}
              </div>
            </section>
          )}

          {items.length === 0 && roadmapItems.length > 0 && (
            <p className="px-1 text-sm text-muted-foreground">
              Nothing is live in this section yet — everything below is roadmap.
            </p>
          )}

          {roadmapItems.length > 0 && (
            <section aria-label={roadmapTitle}>
              <div className="flex items-center gap-3 px-1" role="separator" aria-orientation="horizontal">
                <div className="h-px flex-1 bg-border" aria-hidden="true" />
                <div className="text-xs font-semibold uppercase tracking-[0.18em] text-muted-foreground whitespace-nowrap">
                  {roadmapTitle} · {roadmapItems.length}
                </div>
                <div className="h-px flex-1 bg-border" aria-hidden="true" />
              </div>
              {roadmapDescription && (
                <p className="mt-2 px-1 text-xs text-muted-foreground">{roadmapDescription}</p>
              )}
              <div className={cn(
                "mt-3 grid gap-3",
                launcherMode
                  ? "grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-8"
                  : "grid-cols-2 md:grid-cols-3 lg:grid-cols-5 xl:grid-cols-6",
              )}>
                {roadmapItems.map((item) => (
                  <StrataCard
                    key={item.id}
                    item={item}
                    onItemClick={onItemClick}
                    dimmed
                    launcherMode={launcherMode}
                    tooltipBoundary={tooltipBoundary}
                  />
                ))}
              </div>
            </section>
          )}
        </div>
      </motion.div>
    </div>
    </TooltipProvider>
  );
}
