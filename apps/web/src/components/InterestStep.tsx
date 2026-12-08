import { useState } from 'react';
import {
  INTEREST_CATEGORIES,
  getTotalInterestCount,
  addCustomInterest,
  toggleInterest,
} from '../utils/interests';
import { saveInterests } from './FeedColumn';
import InterestSuggestions from './InterestSuggestions';
import AddCustomInterest from './AddCustomInterest';

const TOTAL_INTERESTS = getTotalInterestCount();

interface Props {
  onComplete: () => void;
  onSkip: () => void;
}

export default function InterestStep({ onComplete, onSkip }: Props) {
  const [selectedInterests, setSelectedInterests] = useState<string[]>([]);
  const [expandedCat, setExpandedCat] = useState<string | null>(INTEREST_CATEGORIES[0]?.id || null);

  const handleSave = async () => {
    if (selectedInterests.length < 3) return;
    await saveInterests(selectedInterests);
    onComplete();
  };

  return (
    <div
      style={{
        position: 'fixed',
        inset: 0,
        zIndex: 10003,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        background: 'rgba(0, 0, 0, 0.8)',
      }}
    >
      <div
        style={{
          background: 'var(--bg-secondary, #1a1a2e)',
          border: '1px solid var(--accent)',
          borderRadius: 8,
          padding: 20,
          maxWidth: 520,
          width: '90%',
          maxHeight: '80vh',
          overflow: 'hidden',
          display: 'flex',
          flexDirection: 'column',
        }}
      >
        <div style={{ fontFamily: 'var(--font-retro)', fontSize: 20, color: 'var(--accent)', marginBottom: 8 }}>
          Pick your interests
        </div>
        <p style={{ color: 'var(--text-muted)', fontSize: 13, marginBottom: 16 }}>
          Your feed will be populated with content matching your selections. Pick any that interest you.
        </p>

        <div style={{ overflowY: 'auto', flex: 1, marginBottom: 16 }}>
          {INTEREST_CATEGORIES.map(cat => (
            <div key={cat.id} style={{ marginBottom: 4 }}>
              <button
                type="button"
                aria-expanded={expandedCat === cat.id}
                aria-controls={`interest-cat-${cat.id}`}
                onClick={() => setExpandedCat(expandedCat === cat.id ? null : cat.id)}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 8,
                  padding: '8px 12px',
                  borderRadius: 4,
                  cursor: 'pointer',
                  appearance: 'none',
                  font: 'inherit',
                  color: 'inherit',
                  textAlign: 'left',
                  width: '100%',
                  boxSizing: 'border-box',
                  background: expandedCat === cat.id ? 'color-mix(in srgb, var(--accent) 5%, transparent)' : 'transparent',
                  border: 'none',
                  borderBottom: '1px solid var(--border-color)',
                }}
              >
                <span style={{ fontFamily: 'var(--font-retro)', fontSize: 14, flex: 1 }}>
                  {cat.label}
                </span>
                <span style={{ color: 'var(--text-muted)', fontSize: 12 }}>
                  {selectedInterests.filter(id => cat.interests.some(i => i.id === id)).length}/{cat.interests.length}
                </span>
                <span style={{
                  color: 'var(--text-muted)',
                  fontSize: 10,
                  transform: expandedCat === cat.id ? 'rotate(90deg)' : 'none',
                  transition: 'transform 0.2s',
                }}>
                  ▶
                </span>
              </button>
              {expandedCat === cat.id && (
                <div
                  id={`interest-cat-${cat.id}`}
                  style={{ display: 'flex', flexWrap: 'wrap', gap: 6, padding: '8px 12px' }}
                >
                  {cat.interests.map(interest => {
                    const isSelected = selectedInterests.includes(interest.id);
                    return (
                      <button
                        key={interest.id}
                        type="button"
                        aria-pressed={isSelected}
                        onClick={() => setSelectedInterests(prev => toggleInterest(prev, interest.id))}
                        className={`chip ${isSelected ? 'selected' : ''}`}
                      >
                        {interest.emoji} {interest.label}
                      </button>
                    );
                  })}
                  <InterestSuggestions
                    interests={selectedInterests}
                    categoryId={cat.id}
                    onToggle={(id) => setSelectedInterests(prev => toggleInterest(prev, id))}
                  />
                </div>
              )}
            </div>
          ))}
        </div>

        <AddCustomInterest
          interests={selectedInterests}
          onAdd={(text) => setSelectedInterests(prev => addCustomInterest(prev, text))}
        />

        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', borderTop: '1px solid var(--border-color)', paddingTop: 12 }}>
          <span style={{ color: 'var(--text-muted)', fontSize: 12 }}>
            {selectedInterests.length < 3
              ? `Pick at least 3 (${selectedInterests.length}/3)`
              : `${selectedInterests.length} of ${TOTAL_INTERESTS} selected`}
          </span>
          <div style={{ display: 'flex', gap: 8 }}>
            <button className="btn-link" onClick={onSkip} style={{ color: 'var(--text-muted)', fontSize: 12 }}>
              Skip
            </button>
            <button
              className="btn"
              onClick={handleSave}
              disabled={selectedInterests.length < 3}
              style={{
                background: selectedInterests.length >= 3 ? 'var(--accent)' : undefined,
                color: selectedInterests.length >= 3 ? '#000' : undefined,
                border: selectedInterests.length >= 3 ? 'none' : undefined,
                fontWeight: 600,
                fontSize: 12,
                padding: '8px 14px',
                opacity: selectedInterests.length >= 3 ? 1 : 0.4,
              }}
            >
              {selectedInterests.length < 3 ? 'Pick at least 3' : `Save ${selectedInterests.length} interests`}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
