import { useMemo, useState } from "react";
import { BookMarked, Plus, Settings2, Trash2, X } from "lucide-react";
import { useI18n, type MessageKey } from "../../i18n";
import {
  GLOSSARY_CATEGORIES,
  activeGlossaryTerms,
  loadGlossaryCustomization,
  matchedGlossaryTerms,
  replaceTermInSections,
  saveGlossaryCustomization,
  type GlossaryCategory,
  type GlossaryCustomization,
  type GlossaryTerm,
} from "../../lib/glossary";
import type { PromptSectionValue } from "../../lib/types";

interface GlossaryPanelProps {
  sections: PromptSectionValue[];
  onApplyReplacement: (next: PromptSectionValue[]) => boolean;
}

const CATEGORY_KEYS: Record<GlossaryCategory, MessageKey> = {
  frontend_visual: "glossary.category.frontend",
  backend_api: "glossary.category.backend",
  database: "glossary.category.database",
  performance: "glossary.category.performance",
  security: "glossary.category.security",
  testing: "glossary.category.testing",
};

export function GlossaryPanel({
  sections,
  onApplyReplacement,
}: GlossaryPanelProps) {
  const { t } = useI18n();
  const [customization, setCustomization] = useState<GlossaryCustomization>(
    loadGlossaryCustomization,
  );
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [managing, setManaging] = useState(false);
  const [query, setQuery] = useState("");
  const [newTerm, setNewTerm] = useState("");
  const [newExplanation, setNewExplanation] = useState("");
  const [newReplacements, setNewReplacements] = useState("");
  const [newCategory, setNewCategory] =
    useState<GlossaryCategory>("frontend_visual");
  const [notice, setNotice] = useState<string | null>(null);

  const terms = useMemo(() => activeGlossaryTerms(customization), [customization]);
  const matched = useMemo(
    () => matchedGlossaryTerms(sections, terms),
    [sections, terms],
  );
  const selected = terms.find((term) => term.id === selectedId) ?? null;
  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return terms;
    return terms.filter(
      (term) =>
        term.term.toLowerCase().includes(needle) ||
        term.explanation.toLowerCase().includes(needle),
    );
  }, [query, terms]);

  const update = (next: GlossaryCustomization) => {
    setCustomization(next);
    saveGlossaryCustomization(next);
  };

  const applyReplacement = (term: GlossaryTerm, replacement: string) => {
    const next = replaceTermInSections(sections, term.term, replacement);
    const applied = onApplyReplacement(next);
    setNotice(applied ? t("glossary.applied") : t("glossary.noChange"));
  };

  const hideTerm = (id: string) => {
    if (customization.hidden.includes(id)) return;
    update({ ...customization, hidden: [...customization.hidden, id] });
    if (selectedId === id) setSelectedId(null);
  };

  const restoreTerms = () => update({ ...customization, hidden: [] });

  const removeCustom = (id: string) => {
    update({
      ...customization,
      custom: customization.custom.filter((term) => term.id !== id),
    });
    if (selectedId === id) setSelectedId(null);
  };

  const addCustom = () => {
    const term = newTerm.trim();
    const explanation = newExplanation.trim();
    const replacements = newReplacements
      .split(/[,，|]/)
      .map((value) => value.trim())
      .filter(Boolean)
      .slice(0, 8);
    if (!term || !explanation || replacements.length === 0) {
      setNotice(t("glossary.formInvalid"));
      return;
    }
    if (term.length > 60 || explanation.length > 300) {
      setNotice(t("glossary.formInvalid"));
      return;
    }
    const entry: GlossaryTerm = {
      id: `custom:${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
      category: newCategory,
      term,
      explanation,
      replacements,
      builtin: false,
    };
    update({ ...customization, custom: [...customization.custom, entry] });
    setNewTerm("");
    setNewExplanation("");
    setNewReplacements("");
    setNotice(t("glossary.added"));
  };

  return (
    <div className="panel glossary-panel">
      <div className="panel-heading">
        <div>
          <span className="section-kicker">{t("glossary.title")}</span>
          <span className="panel-subtle">{t("glossary.subtitle")}</span>
        </div>
        <button
          type="button"
          className="icon-button subtle"
          aria-label={managing ? t("glossary.closeManage") : t("glossary.manage")}
          onClick={() => setManaging((value) => !value)}
        >
          {managing ? <X size={15} /> : <Settings2 size={15} />}
        </button>
      </div>

      {matched.length > 0 ? (
        <div className="glossary-chip-list">
          {matched.map((term) => (
            <button
              type="button"
              key={term.id}
              className={`glossary-chip ${selectedId === term.id ? "selected" : ""}`}
              onClick={() =>
                setSelectedId((current) => (current === term.id ? null : term.id))
              }
            >
              <BookMarked size={11} />
              {term.term}
            </button>
          ))}
        </div>
      ) : (
        <div className="rail-empty compact">
          <BookMarked size={18} />
          <p>{t("glossary.noMatched")}</p>
        </div>
      )}

      {selected && (
        <div className="glossary-detail">
          <div className="glossary-detail-head">
            <strong>{selected.term}</strong>
            <span>{t(CATEGORY_KEYS[selected.category])}</span>
          </div>
          <p>{selected.explanation}</p>
          <div className="glossary-replacements">
            <span>{t("glossary.replaceWith")}</span>
            {selected.replacements.map((replacement) => (
              <button
                type="button"
                key={replacement}
                className="secondary-button compact"
                onClick={() => applyReplacement(selected, replacement)}
              >
                {replacement}
              </button>
            ))}
          </div>
        </div>
      )}

      {notice && (
        <div className="glossary-notice" role="status">
          {notice}
        </div>
      )}

      {managing && (
        <div className="glossary-manager">
          <div className="glossary-form">
            <select
              value={newCategory}
              aria-label={t("glossary.categoryLabel")}
              onChange={(event) =>
                setNewCategory(event.target.value as GlossaryCategory)
              }
            >
              {GLOSSARY_CATEGORIES.map((category) => (
                <option value={category} key={category}>
                  {t(CATEGORY_KEYS[category])}
                </option>
              ))}
            </select>
            <input
              value={newTerm}
              placeholder={t("glossary.termLabel")}
              onChange={(event) => setNewTerm(event.target.value)}
            />
            <input
              value={newExplanation}
              placeholder={t("glossary.explanationLabel")}
              onChange={(event) => setNewExplanation(event.target.value)}
            />
            <input
              value={newReplacements}
              placeholder={t("glossary.replacementsPlaceholder")}
              onChange={(event) => setNewReplacements(event.target.value)}
            />
            <button type="button" className="secondary-button" onClick={addCustom}>
              <Plus size={13} />
              {t("glossary.add")}
            </button>
          </div>
          <div className="glossary-manager-tools">
            <div className="search-box grow">
              <input
                value={query}
                placeholder={t("glossary.search")}
                onChange={(event) => setQuery(event.target.value)}
              />
            </div>
            {customization.hidden.length > 0 && (
              <button type="button" className="ghost-button" onClick={restoreTerms}>
                {t("glossary.restore", { count: customization.hidden.length })}
              </button>
            )}
          </div>
          <div className="glossary-term-list">
            {filtered.map((term) => (
              <div className="glossary-term-row" key={term.id}>
                <span>
                  <strong>{term.term}</strong>
                  <small>{t(CATEGORY_KEYS[term.category])}</small>
                </span>
                <button
                  type="button"
                  className="icon-button subtle"
                  aria-label={t("glossary.hide")}
                  onClick={() =>
                    term.builtin ? hideTerm(term.id) : removeCustom(term.id)
                  }
                >
                  <Trash2 size={13} />
                </button>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
