import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import type { AIProvider, AIProviderModel } from "@/lib/api/system/ai-configuration";
import type { AgentFormState } from "../types";

interface AgentDialogProps {
  title: string;
  description: string;
  form: AgentFormState;
  setForm: React.Dispatch<React.SetStateAction<AgentFormState>>;
  onSubmit: () => void;
  submitLabel: string;
  pending: boolean;
  trigger?: React.ReactNode;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  providers: AIProvider[];
  models: AIProviderModel[];
}

export function AgentDialog({
  title,
  description,
  form,
  setForm,
  onSubmit,
  submitLabel,
  pending,
  trigger,
  open,
  onOpenChange,
  providers,
  models,
}: AgentDialogProps) {
  const providerModels = form.provider_id
    ? models.filter((model) => String(model.provider_id) === form.provider_id)
    : models;

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      {trigger ? <DialogTrigger asChild>{trigger}</DialogTrigger> : null}
      <DialogContent className="max-w-2xl max-h-[85vh] overflow-y-auto">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>

        <div className="grid gap-4 py-4 md:grid-cols-2">
          <div className="space-y-2">
            <Label>Agent Key</Label>
            <Input
              value={form.agent_key}
              onChange={(event) =>
                setForm((current) => ({ ...current, agent_key: event.target.value }))
              }
              placeholder="reevu"
            />
          </div>

          <div className="space-y-2">
            <Label>Display Name</Label>
            <Input
              value={form.display_name}
              onChange={(event) =>
                setForm((current) => ({ ...current, display_name: event.target.value }))
              }
              placeholder="REEVU"
            />
          </div>

          <div className="space-y-2">
            <Label>Provider Override</Label>
            <Select
              value={form.provider_id || "__none__"}
              onValueChange={(value) =>
                setForm((current) => ({
                  ...current,
                  provider_id: value === "__none__" ? "" : value,
                  provider_model_id: "",
                }))
              }
            >
              <SelectTrigger>
                <SelectValue placeholder="Routing default" />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="__none__">Routing default (no override)</SelectItem>
                {providers.map((provider) => (
                  <SelectItem key={provider.id} value={String(provider.id)}>
                    {provider.display_name}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>

          <div className="space-y-2">
            <Label>Model Override</Label>
            <Select
              value={form.provider_model_id || "__none__"}
              onValueChange={(value) =>
                setForm((current) => ({
                  ...current,
                  provider_model_id: value === "__none__" ? "" : value,
                }))
              }
              disabled={!form.provider_id || providerModels.length === 0}
            >
              <SelectTrigger>
                <SelectValue placeholder="Provider default" />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="__none__">Provider default (no override)</SelectItem>
                {providerModels.map((model) => (
                  <SelectItem key={model.id} value={String(model.id)}>
                    {model.display_name || model.model_name}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>

          <div className="space-y-2 md:col-span-2">
            <Label>System Prompt Override</Label>
            <Textarea
              value={form.system_prompt_override}
              onChange={(event) =>
                setForm((current) => ({ ...current, system_prompt_override: event.target.value }))
              }
              placeholder="Leave empty to use the built-in REEVU system prompt."
              rows={3}
            />
          </div>

          <div className="space-y-2">
            <Label>Sampling Temperature</Label>
            <Input
              value={form.sampling_temperature}
              onChange={(event) =>
                setForm((current) => ({ ...current, sampling_temperature: event.target.value }))
              }
              placeholder="0.7"
            />
          </div>

          <div className="space-y-2">
            <Label>Max Tokens</Label>
            <Input
              value={form.max_tokens}
              onChange={(event) =>
                setForm((current) => ({ ...current, max_tokens: event.target.value }))
              }
              placeholder="8192"
            />
          </div>

          <div className="space-y-2 md:col-span-2">
            <Label>Capability Overrides (comma-separated)</Label>
            <Input
              value={form.capability_overrides}
              onChange={(event) =>
                setForm((current) => ({ ...current, capability_overrides: event.target.value }))
              }
              placeholder="chat, reasoning"
            />
          </div>

          <div className="space-y-2">
            <Label>Tool Policy (JSON)</Label>
            <Textarea
              value={form.tool_policy}
              onChange={(event) =>
                setForm((current) => ({ ...current, tool_policy: event.target.value }))
              }
              placeholder='{"allow": ["evidence_gather"]}'
              rows={3}
            />
          </div>

          <div className="space-y-2">
            <Label>Default Task Context (JSON)</Label>
            <Textarea
              value={form.default_task_context}
              onChange={(event) =>
                setForm((current) => ({ ...current, default_task_context: event.target.value }))
              }
              placeholder='{"lane": "breeding"}'
              rows={3}
            />
          </div>

          <div className="flex items-center gap-2 md:col-span-2">
            <Switch
              checked={form.is_active}
              onCheckedChange={(checked) =>
                setForm((current) => ({ ...current, is_active: checked }))
              }
            />
            <Label>Active</Label>
          </div>
        </div>

        <DialogFooter>
          <Button onClick={onSubmit} disabled={pending}>
            {pending ? "Saving..." : submitLabel}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
