/**
 * FAQ - Frequently Asked Questions
 * Common questions and answers about Bijmantra
 */
import { useState } from 'react'
import { Link } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Badge } from '@/components/ui/badge'
import { Input } from '@/components/ui/input'

interface FAQItem {
  id: string
  question: string
  answer: string
  category: string
}

const faqItems: FAQItem[] = [
  // Getting Started
  {
    id: 'gs-1',
    question: 'What is Bijmantra?',
    answer: 'Bijmantra is a pre-production agricultural platform prototype focused on plant-science workflows and a future Rust-based Cell Architecture. The name "Bijmantra" comes from Sanskrit, meaning "seed mantra".',
    category: 'getting-started'
  },
  {
    id: 'gs-2',
    question: 'Do I need a backend server?',
    answer: 'The frontend can be explored as a development prototype, but persistent and server-backed behavior requires the repository\'s configured local runtimes. Individual screens may be partial, and no production service is implied.',
    category: 'getting-started'
  },
  {
    id: 'gs-3',
    question: 'Is Bijmantra free to use?',
    answer: 'Bijmantra is source-available under the BijMantra Commercial Source License and its Research, Education & Evaluation Addendum. Non-production research, education, and evaluation rights are defined by those files; production and commercial use require a separate written agreement.',
    category: 'getting-started'
  },
  {
    id: 'gs-4',
    question: 'What browsers are supported?',
    answer: 'Bijmantra works best on modern browsers like Chrome, Firefox, Safari, and Edge. For Chrome AI features (local AI processing), Chrome 138 or later is required. The app is also a Progressive Web App (PWA) that can be installed on your device.',
    category: 'getting-started'
  },
  
  // Data Management
  {
    id: 'dm-1',
    question: 'How do I import existing data?',
    answer: 'Go to Import/Export in the Tools section. You can import data from CSV, Excel, or BrAPI-formatted JSON files. The system will validate your data and show any errors before importing. Templates are available for each data type.',
    category: 'data'
  },
  {
    id: 'dm-2',
    question: 'Can I export my data?',
    answer: 'Yes! All data can be exported in multiple formats including CSV, Excel, and BrAPI JSON. Go to Import/Export or use the export button on any list view. You can also generate formatted reports from the Reports section.',
    category: 'data'
  },
  {
    id: 'dm-3',
    question: 'Is my data secure?',
    answer: 'Bijmantra is pre-production and has not established a production security posture. Use only development, test, or evaluation data unless a separately reviewed deployment and data-governance plan explicitly authorizes otherwise.',
    category: 'data'
  },
  {
    id: 'dm-4',
    question: 'Does Bijmantra work offline?',
    answer: 'Bijmantra is low-connectivity aware rather than broadly offline-first. After login, some field workflows can buffer draft work and sync when connectivity returns, but offline behavior depends on the specific surface and deployment.',
    category: 'data'
  },
  
  // Breeding Features
  {
    id: 'bf-1',
    question: 'How do I set up a new breeding program?',
    answer: 'Go to Programs → New Program. Enter your program name, abbreviation, and objectives. You can then create trials, register germplasm, and start collecting data. See the Quick Start Guide for step-by-step instructions.',
    category: 'breeding'
  },
  {
    id: 'bf-2',
    question: 'What trial designs are supported?',
    answer: 'Bijmantra supports common experimental designs including CRD (Completely Randomized Design), RCBD (Randomized Complete Block Design), Alpha-lattice, Augmented designs, and Split-plot designs. Use the Trial Design tool to generate layouts.',
    category: 'breeding'
  },
  {
    id: 'bf-3',
    question: 'How do I track pedigrees?',
    answer: 'Pedigree information is stored with each germplasm entry. You can specify parent1 (female) and parent2 (male) when registering germplasm. The Pedigree Viewer provides visual family trees and ancestry tracking.',
    category: 'breeding'
  },
  {
    id: 'bf-4',
    question: 'Can I calculate selection indices?',
    answer: 'Yes! The Selection Index tool allows you to combine multiple traits with custom weights. You can use economic weights, desired gains, or restriction indices. The tool ranks your germplasm based on the combined index.',
    category: 'breeding'
  },
  
  // AI Features
  {
    id: 'ai-1',
    question: 'What AI features are available?',
    answer: 'REEVU is Bijmantra\'s primary in-app AI for breeding analysis, scientific reasoning, and recommendations. It can run through managed providers configured in AI Settings. Chrome Built-in AI remains available as a secondary local option for on-device help when supported by your browser.',
    category: 'ai'
  },
  {
    id: 'ai-2',
    question: 'Do I need an API key for AI features?',
    answer: 'Not always. If your organization has already configured a managed REEVU provider, you can use REEVU without adding your own key. If no managed provider is configured yet, an administrator can add one in Settings → AI Settings. Chrome Built-in AI runs locally in your browser and does not require an API key.',
    category: 'ai'
  },
  {
    id: 'ai-3',
    question: 'Is my data sent to AI providers?',
    answer: 'When using Cloud AI, your queries and relevant data context are sent to the AI provider. When using Chrome Built-in AI, all processing happens locally on your device - no data leaves your computer. Choose based on your privacy requirements.',
    category: 'ai'
  },
  {
    id: 'ai-4',
    question: 'How do I enable Chrome AI?',
    answer: 'Chrome AI requires Chrome 138+ with specific flags enabled. Go to chrome://flags and enable the Gemini Nano flags, then download the model from chrome://components. See the Chrome AI page for detailed setup instructions.',
    category: 'ai'
  },
  
  // Technical
  {
    id: 'tech-1',
    question: 'What is BrAPI?',
    answer: 'BrAPI (Breeding API) is a standardized RESTful web-service specification for plant-breeding data. BrAPI v2.1 is an interoperability target for applicable Bijmantra capabilities, but support must be verified capability by capability against the active API contract.',
    category: 'technical'
  },
  {
    id: 'tech-2',
    question: 'Can I connect to my existing BrAPI server?',
    answer: 'There is no blanket arbitrary-server compatibility guarantee. A BrAPI integration must be validated for the specific calls, authentication, data mapping, and capability scope required by the target server.',
    category: 'technical'
  },
  {
    id: 'tech-3',
    question: 'How do I deploy Bijmantra for my organization?',
    answer: 'Bijmantra is not ready for operational or production deployment. The current frontend and Python backend are prototype surfaces, while the production topology is being defined around Rust cells. Production use also requires a separate written license agreement.',
    category: 'technical'
  },
  {
    id: 'tech-4',
    question: 'Can I customize Bijmantra?',
    answer: 'Source review and modification rights are governed by the repository license and Research, Education & Evaluation Addendum. Read those terms before modifying or deploying the project; source availability does not grant permissive open-source rights.',
    category: 'technical'
  },
]

const categories = [
  { id: 'all', label: 'All Questions', icon: '❓' },
  { id: 'getting-started', label: 'Getting Started', icon: '🚀' },
  { id: 'data', label: 'Data Management', icon: '💾' },
  { id: 'breeding', label: 'Breeding Features', icon: '🌱' },
  { id: 'ai', label: 'AI Features', icon: '🤖' },
  { id: 'technical', label: 'Technical', icon: '⚙️' },
]

export function FAQ() {
  const [searchQuery, setSearchQuery] = useState('')
  const [selectedCategory, setSelectedCategory] = useState('all')
  const [expandedId, setExpandedId] = useState<string | null>(null)

  const filteredFAQs = faqItems.filter(item => {
    const matchesSearch = item.question.toLowerCase().includes(searchQuery.toLowerCase()) ||
                         item.answer.toLowerCase().includes(searchQuery.toLowerCase())
    const matchesCategory = selectedCategory === 'all' || item.category === selectedCategory
    return matchesSearch && matchesCategory
  })

  return (
    <div className="space-y-6 animate-fade-in">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Frequently Asked Questions</h1>
          <p className="text-muted-foreground mt-1">Find answers to common questions</p>
        </div>
        <Link to="/help">
          <Button variant="outline">← Back to Help</Button>
        </Link>
      </div>

      {/* Search */}
      <Card>
        <CardContent className="pt-6 space-y-4">
          <Input
            type="search"
            placeholder="Search questions..."
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            className="max-w-md"
          />
          <div className="flex flex-wrap gap-2">
            {categories.map(cat => (
              <Button
                key={cat.id}
                variant={selectedCategory === cat.id ? 'default' : 'outline'}
                size="sm"
                onClick={() => setSelectedCategory(cat.id)}
              >
                {cat.icon} {cat.label}
              </Button>
            ))}
          </div>
        </CardContent>
      </Card>

      {/* FAQ List */}
      <div className="space-y-3">
        {filteredFAQs.map(item => (
          <Card 
            key={item.id}
            className={`cursor-pointer transition-all ${expandedId === item.id ? 'ring-2 ring-primary' : ''}`}
            onClick={() => setExpandedId(expandedId === item.id ? null : item.id)}
          >
            <CardContent className="pt-4">
              <div className="flex items-start gap-3">
                <span className="text-xl flex-shrink-0">
                  {expandedId === item.id ? '➖' : '➕'}
                </span>
                <div className="flex-1">
                  <h3 className="font-semibold">{item.question}</h3>
                  {expandedId === item.id && (
                    <div className="mt-3 pt-3 border-t">
                      <p className="text-muted-foreground whitespace-pre-line">{item.answer}</p>
                    </div>
                  )}
                </div>
                <Badge variant="outline" className="flex-shrink-0">
                  {categories.find(c => c.id === item.category)?.label}
                </Badge>
              </div>
            </CardContent>
          </Card>
        ))}
      </div>

      {filteredFAQs.length === 0 && (
        <div className="text-center py-12">
          <span className="text-4xl">🔍</span>
          <p className="mt-2 text-muted-foreground">No questions found matching your search</p>
        </div>
      )}

      {/* Still Need Help */}
      <Card className="border-green-200 bg-green-50">
        <CardContent className="pt-6">
          <div className="flex flex-col md:flex-row items-center justify-between gap-4">
            <div className="flex items-center gap-4">
              <span className="text-4xl">💬</span>
              <div>
                <h3 className="font-semibold">Still have questions?</h3>
                <p className="text-sm text-muted-foreground">
                  Ask REEVU or check the documentation
                </p>
              </div>
            </div>
            <div className="flex gap-2">
              <Link to="/ai-assistant">
                <Button>🤖 Ask REEVU</Button>
              </Link>
              <Link to="/glossary">
                <Button variant="outline">📖 Glossary</Button>
              </Link>
            </div>
          </div>
        </CardContent>
      </Card>
    </div>
  )
}
