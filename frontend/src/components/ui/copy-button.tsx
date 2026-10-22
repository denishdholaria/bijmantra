import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Check, Copy } from 'lucide-react';

/**
 * CopyButton — explicit copy action for opaque identifiers.
 *
 * Writes the exact canonical `value` (UUIDv7, domain code, accession number,
 * opaque cross-cell reference) to the clipboard without transformation.
 * Displays may truncate or label elsewhere; this button always copies bytes
 * verbatim. Falls back to a hidden textarea + execCommand where the async
 * clipboard API is unavailable (non-secure contexts, older browsers).
 */
export function CopyButton({ value, label, className }: { value: string; label?: string; className?: string }) {
  const [copied, setCopied] = useState(false);

  const copy = async () => {
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(value);
      } else {
        const area = document.createElement('textarea');
        area.value = value;
        area.setAttribute('readonly', '');
        area.style.position = 'absolute';
        area.style.left = '-9999px';
        document.body.appendChild(area);
        area.select();
        document.execCommand('copy');
        document.body.removeChild(area);
      }
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      setCopied(false);
    }
  };

  return (
    <Button
      type="button"
      variant="ghost"
      size="icon"
      className={`h-6 w-6${className ? ` ${className}` : ''}`}
      onClick={copy}
      title={copied ? 'Copied' : `Copy ${label ?? 'value'}: ${value}`}
      aria-label={copied ? 'Copied to clipboard' : `Copy ${label ?? 'value'} to clipboard`}
    >
      {copied ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
    </Button>
  );
}
