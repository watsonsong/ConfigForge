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
    if (!Data.TryResolveItemsRarity(Item, Rarity) || Rarity.RarityId != 2
        || Rarity.StandardColor.length() != 4 || Rarity.StandardColor[0] != 255.0)
        return 4;
    FClassLevelsRow Level;
    if (!Data.ClassLevels.TryGetByClassLevel(1, 1, Level) || Level.Attributes.MaxHealth != 120)
        return 5;
    if (!Data.GameRules.PvpEnabled || Data.GameRules.StarterReward.ItemIds[1] != 2002
        || Data.GameRules.GridSize[0] != 16 || Data.GameRules.SpawnPosition[2] != 3.5)
        return 6;

    array<FItemsRow> Group = Data.Items.GetByRarity(2);
    if (Group.length() != 4 || Group[0].Id != 2001 || Group[1].Id != 2002
        || Group[2].Id != 3001 || Group[3].Id != 4001 || Data.Items.GetByRarity(99).length() != 0)
        return 11;
    Group[0].Id = 0;
    if (Data.Items.GetByRarity(2)[0].Id != 2001) return 12;
    if (!Data.Quests.TryGetByTypeOrder(EQuestType::Story, 1, Quest) || Quest.QuestId != 5001)
        return 13;
    FClassesRow Profession;
    if (!Data.TryResolveQuestsRequiredClass(Quest, Profession) || Profession.ClassId != 1)
        return 14;
    Quest.HasRequiredClassId = false;
    if (Data.TryResolveQuestsRequiredClass(Quest, Profession) || Profession.ClassId != 0)
        return 15;
    array<FQuestsRow> Parents;
    if (!Data.Quests.TryGetById(5002, Quest) || !Data.TryResolveQuestsPrerequisiteQuests(Quest, Parents)
        || Parents.length() != 1 || Parents[0].QuestId != 5001) return 16;
    if (!Data.TryResolveGameRulesStarterItems(Data.GameRules, Group)
        || Group.length() != 2 || Group[0].Id != 2001 || Group[1].Id != 2002) return 17;
    FGameRulesObject Rules = Data.GameRules;
    Rules.StarterItemIds.insertLast(999999);
    if (Data.TryResolveGameRulesStarterItems(Rules, Group) || Group.length() != 0) return 18;
    if (!Data.LoadJson("Moved", Error) || Data.Items.GetByRarity(2).length() != 3
        || Data.Items.GetByRarity(3)[0].Id != 2001) return 19;

    // A different price in an early table must not leak through a late failure.
    if (Data.LoadJson("InvalidEnum", Error) || Error.findFirst("quests[0].quest_type") < 0)
        return 7;
    if (Data.LoadJson("InvalidObject", Error) || Error.findFirst("game_rules.grid_size") < 0)
        return 8;
    if (!Data.Items.TryGetById(2001, Item) || Item.Price != 5) return 9;
    if (Data.Items.GetByRarity(2).length() != 3 || !Data.TryResolveItemsRarity(Item, Rarity)
        || Rarity.RarityId != 3) return 20;
    if (!Data.LoadJson("Json", Error) || Data.Items.GetByRarity(2).length() != 4) return 10;
    print("PASS: standard project, quest 5001, indexes, groups, forward relations, singleton and rollback\n");
    return 0;
}
