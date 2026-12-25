import { fireEvent, render, screen } from '@testing-library/react'
import type { ComponentProps } from 'react'
import { describe, expect, it, vi } from 'vitest'
import { ReevuComposer } from './ReevuComposer'
import type { ReevuAttachment } from '@/platform/ai-runtime/useReevuChat'

const baseVoice = {
	isListening: false,
	startListening: vi.fn(),
	stopListening: vi.fn(),
	isSupported: true,
	error: null,
}

const attachment: ReevuAttachment = {
	id: 'file-1',
	name: 'trial-summary.csv',
	size: 2048,
	mime_type: 'text/csv',
	status: 'ready',
	preview: 'plot,yield\nA,42',
}

function renderComposer(overrides: Partial<ComponentProps<typeof ReevuComposer>> = {}) {
	const props: ComponentProps<typeof ReevuComposer> = {
		input: '',
		setInput: vi.fn(),
		isProcessing: false,
		onSend: vi.fn(),
		voice: baseVoice,
		agentMode: 'auto',
		onAgentModeChange: vi.fn(),
		attachments: [],
		onAttachFiles: vi.fn(),
		onRemoveAttachment: vi.fn(),
		...overrides,
	}

	return {
		props,
		...render(<ReevuComposer {...props} />),
	}
}

describe('ReevuComposer', () => {
	it('allows selecting an agent mode', () => {
		const onAgentModeChange = vi.fn()
		renderComposer({ onAgentModeChange })

		fireEvent.change(screen.getByRole('combobox', { name: /agent mode/i }), { target: { value: 'validate' } })

		expect(onAgentModeChange).toHaveBeenCalledWith('validate')
	})

	it('renders attachment chips and removes an attachment', () => {
		const onRemoveAttachment = vi.fn()
		renderComposer({ attachments: [attachment], onRemoveAttachment })

		expect(screen.getByText('trial-summary.csv')).toBeInTheDocument()

		fireEvent.click(screen.getByRole('button', { name: /remove trial-summary\.csv/i }))

		expect(onRemoveAttachment).toHaveBeenCalledWith('file-1')
	})

	it('blocks Enter and Send until the selected file has finished loading', () => {
		const { props } = renderComposer({ input: 'Analyze', attachments: [{ ...attachment, status: 'reading', preview: undefined }] })
		expect(screen.getByText('Reading…')).toBeInTheDocument()
		expect(screen.getByRole('button', { name: /send message/i })).toBeDisabled()
		fireEvent.keyDown(screen.getByLabelText('Message REEVU'), { key: 'Enter' })
		expect(props.onSend).not.toHaveBeenCalled()
	})

	it('distinguishes partial text from unreadable files', () => {
		renderComposer({ attachments: [
			{ ...attachment, preview_truncated: true },
			{ ...attachment, id: 'bad', name: 'bad.pdf', status: 'metadata_only', preview: undefined, reason: 'No selectable text found' },
		] })
		expect(screen.getByText('Partial preview')).toBeInTheDocument()
		expect(screen.getByText(/File info only.*No selectable text found/)).toBeInTheDocument()
	})

	it('can send with an attachment-only prompt', () => {
		const onSend = vi.fn()
		renderComposer({ attachments: [attachment], onSend })

		fireEvent.click(screen.getByRole('button', { name: /send message to reevu/i }))

		expect(onSend).toHaveBeenCalled()
	})

	it('runs a typed direct step without a provider, prompt or disclosure to an AI model', () => {
		const setPlan = vi.fn()
		const toolControls = {
			enabled: true, scope: 'account', codex: false, advisory: false, discoveryFailed: false,
			plan: { calls: [] }, allowTools: false, setPlan, retryDiscovery: vi.fn(), requestError: '',
			specs: [{
				name: 'read_spreadsheet', description: 'Read rows',
				input_schema: { properties: { file_id: { type: 'string' }, limit: { type: 'integer', minimum: 1, maximum: 100 } } },
			}],
		}
		const { props, rerender } = renderComposer({
			toolControls, attachments: [{ ...attachment, toolFile: { id: attachment.id, text: attachment.preview, truncated: false } }],
		})
		expect(screen.getByText('Data ready')).toBeInTheDocument()
		expect(screen.queryByText(/your AI provider receives/i)).toBeNull()
		expect(screen.getByRole('button', { name: /send message/i })).toBeDisabled()
		fireEvent.click(screen.getByRole('button', { name: /Tools \(1\)/ }))
		fireEvent.change(screen.getByRole('combobox', { name: 'Tool' }), { target: { value: 'read_spreadsheet' } })
		fireEvent.change(screen.getByRole('combobox', { name: 'Attachment' }), { target: { value: attachment.id } })
		fireEvent.change(screen.getByLabelText('Limit'), { target: { value: '5' } })
		fireEvent.click(screen.getByRole('button', { name: 'Add step 1' }))
		const plan = { calls: [{ name: 'read_spreadsheet', arguments: { file_id: attachment.id, limit: 5 } }] }
		expect(setPlan).toHaveBeenCalledWith(plan)
		rerender(<ReevuComposer {...props} toolControls={{ ...toolControls, plan }} />)
		fireEvent.click(screen.getByRole('button', { name: /send message/i }))
		expect(props.onSend).toHaveBeenCalledOnce()
	})

	it('passes selected files to the attachment handler', () => {
		const onAttachFiles = vi.fn()
		renderComposer({ onAttachFiles })

		const file = new File(['plot,yield\nA,42'], 'plot.csv', { type: 'text/csv' })
		fireEvent.change(screen.getByLabelText(/attach files to reevu/i), {
			target: { files: [file] },
		})

		expect(onAttachFiles).toHaveBeenCalled()
	})
})
