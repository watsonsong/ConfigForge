// The English chapters use the same input projections and checks as the offline lessons.
function mountLessons(data) {
  for (const form of document.querySelectorAll('[data-lesson]')) {
    form.hidden = false;
    const output = form.querySelector('output');
    const update = () => {
      const fields = new FormData(form);
      let error = '', result = '';
      switch (form.dataset.lesson) {
        case 'sword': {
          const attack = fields.get('attack').trim();
          if (!validSwordAttack(attack)) error = 'Export stopped · attack must be an integer from 1 to 99.';
          else result = JSON.stringify({...data.sword,attack}) + '\nIn game · ' + data.sword.name + ' +' + attack;
          break;
        }
        case 'kind': {
          const value = fields.get('quest_type').trim();
          if (!data.kinds.some(k => k.name === value)) error = 'Unknown QuestType · CF_DATA_INVALID_TYPE';
          else result = 'Valid QuestType · ' + value;
          break;
        }
        case 'cost': {
          const id = Number(fields.get('item_id')), amount = Number(fields.get('amount'));
          const field = costIssue(data,id,amount);
          if (field) error = 'costs[1].' + field + ' · ' +
            (field === 'amount' ? 'field.range_violation' : 'CF_VALIDATION_FOREIGN_KEY');
          else result = 'costs[1] → ' + data.items.find(row => row.id === id).name + ' × ' + amount;
          break;
        }
        case 'fragments': {
          const rules = fragmentRules(data.presence, name => fields.has(name));
          const broken = rules.find(rule => rule.invalid);
          if (broken) error = 'Conflict · ' + broken.text;
          else result = 'Presence checks passed · ' + [...fields.keys()].join(' + ');
          break;
        }
      }
      output.classList.toggle('conflict', !!error);
      output.textContent = error || result;
    };
    form.oninput = update;
    form.onsubmit = event => event.preventDefault();
    form.onreset = () => queueMicrotask(update);
    update();
  }
}
