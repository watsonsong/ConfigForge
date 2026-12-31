// SPDX-License-Identifier: Apache-2.0
#include "Sdk/Tables.as"

int main()
{
    FGameData Data;
    string Error;
    if (!Data.LoadJson("Json", Error)) { print(Error); return 1; }

    FQuestsRow Quest;
    if (!Data.Quests.TryGetById(5001, Quest) || Quest.QuestType != EQuestType::Story
        || !Quest.HasCosts || Quest.Costs.length() != 2 || Quest.Costs[0].ItemId != 2001
        || Quest.Costs[0].Scope != ECostScope::Profession || Quest.Costs[1].HasRequiredLevel)
        return 2;

    FItemsRow Item;
    if (!Data.Items.TryGetById(Quest.Costs[0].ItemId, Item) || Item.Price != 5
        || !Item.HasStack || Item.Stack.MaxStack != 999 || Item.HasAttributes)
        return 3;
    FRarityLevelsRow Rarity;
    if (!Data.RarityLevels.TryGetById(Item.RarityId, Rarity) || Rarity.RarityId != 2
        || Rarity.StandardColor.length() != 4 || Rarity.StandardColor[0] != 255.0)
        return 4;
    FClassLevelsRow Level;
    if (!Data.ClassLevels.TryGetByClassLevel(1, 1, Level) || Level.Attributes.MaxHealth != 120)
        return 5;
    if (!Data.GameRules.PvpEnabled || Data.GameRules.StarterReward.ItemIds[1] != 2002
        || Data.GameRules.GridSize[0] != 16 || Data.GameRules.SpawnPosition[2] != 3.5)
        return 6;

    // A different price in an early table must not leak through a late failure.
    if (Data.LoadJson("InvalidEnum", Error) || Error.findFirst("quests[0].quest_type") < 0)
        return 7;
    if (Data.LoadJson("InvalidObject", Error) || Error.findFirst("game_rules.grid_size") < 0)
        return 8;
    if (!Data.Items.TryGetById(2001, Item) || Item.Price != 5) return 9;
    if (!Data.LoadJson("Json", Error)) return 10;
    print("PASS: standard project, quest 5001, fragments, composite key, singleton and rollback\n");
    return 0;
}
