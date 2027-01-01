# 0036 — Combat attributes, qi and element magic

Status: Accepted 2027-01-02 (design ruling; implementation pending)

## Context

The classic strength/agility/intelligence split couples strength to health and intelligence to mana. Two problems follow: the attribute that defines a build also fixes survival, so a glass cannon is impossible; and melee and magic share one growth curve, so both feel like the same resource with different animations. Melee and magic also want different combat rhythms — one accumulates through exchanges, the other is hoarded before the fight — and a single resource system cannot give both.

## Decision

1. **Three base attributes, decoupled from health and mana.** The base attributes are strength (力量), agility (敏捷) and insight (悟性); level-up points are freely allocated and appear in actual actions:
   - Strength: physical damage, guard-break / poise damage and knockback distance.
   - Agility: movement speed, attack speed (startup and recovery frames) and reaction — wider parry and perfect-dodge windows.
   - Insight: qi gain rate and slower decay of the unfilled qi segment; element absorption rate in the open world and spell proficiency growth.
2. **Health is fixed.** Base health never scales with attributes; survival comes from equipment, armor and shield values, plus avoidance.
3. **Qi is a segmented gauge (KOF style).** Filled segments stay locked for the whole fight and never decay; only the current unfilled segment decays over time. The stat boost reads only the fill ratio of the unfilled segment. A higher segment number means a longer slot, so the boost is earned harder as the fight escalates.
4. **Qi is gained by risk, drained by passivity.** No stamina bar exists. Gain order: parry (shoryuken) > perfect dodge > long-startup attack that lands (gain scales with the move's base startup) > attack blocked without a guard break > attack that breaks the guard > taking damage. Holding guard does not gain qi and drains the unfilled segment. In a war-intent lock (ADR-0030) both sides gain qi; a locked side that backs away to avoid the fight loses double qi and the amount is transferred to the opponent.
5. **Element magic is stored, not generated in combat.** Each element (fire, water, air, earth) has its own slot and slots do not share. A slot's cap is set by the element activity of the surrounding space, not by an attribute. Natural refill is minutes-scale, so refilling mid-fight is not viable: energy is absorbed beforehand and can be preloaded into magic crystals as external ammunition. Element density varies by environment: in environments where one element is dense, that element's slot refills fast and spells using it cost far less, so the surrounding field changes which spells are cheap and drives tactical choice. Spell proficiency lowers cost and raises effect; casting itself has a low execution threshold.
6. **The elements are four — water, fire, air and earth — and a spell is a mix of elements.** The more basic a spell, the purer it is: fireball, water column, earth wall and cyclone are the basic spells, each of a single element. Element mixes have no two-element cap: each spell defines its own recipe of required elements and ratios. Casting a spell raises that spell's proficiency and the affinity of the elements the spell requires.
7. **Magic fills three tactical roles.** Single-point bombardment (on staggered or heavy targets), area clear (removes adds so a clean 1v1 lock can start), and hard-control support (slow, petrify — stops escapes, freezes view rotation and sets up backstab judgements).
8. **No hard class lock.** Every character can use melee weapons and element magic; the build is decided by attribute allocation and the crystals carried in, not by a class chosen at creation.
9. **Safety valves for the numbers table.** (a) The avoidance penalty only fires after a continuous stretch with no offensive intent, no parry and no skill while distance keeps growing — dodging and repositioning are not avoidance. (b) A character has a fixed number of crystal slots, and new crystals cannot be pulled from the pack during a fight, so mages can run dry and be forced to fight with melee. (c) Attack qi gain is computed from the move's base startup, never from the agility-shortened actual time, so agility is not a negative upgrade.

## Why not

- *Strength-bound health and intelligence-bound mana:* the build-defining attribute also fixes survival; a fixed health pool with gear and shields keeps defense a separate equipment axis.
- *A stamina bar:* stamina prices every action the same way and makes defense free once the bar refills; draining qi on guard and pricing all gains by risk makes defense cost the resource that wins fights.
- *Attribute-bound mana pool:* the pool would grow with level and erase the environmental interaction; element activity in the space plus per-element slots makes field and preparation the source of power.
- *A class chosen at creation:* class locks remove the mix of melee and magic that the two-resource design exists to enable; attribute points and crystals carry the identity instead.

## Consequences

- The combat module needs: attribute tables for damage, attack speed and parry/dodge windows; a segmented qi gauge with locked filled segments and an unfilled decay rate; gain tables per source, with attack gain keyed to base startup; a per-element slot resource capped by the field's element activity; crystal items with stored energy and carry slots; a spell proficiency track (cost down, effect up) and a per-element affinity track raised by casting spells that need that element.
- The arena-of-1v1 role split is carried by data: builds such as teleporting petrify assassin, heavy cannon stance, AOE controller and pure martial fighter emerge from point allocation and crystal loadout, with no class table.
- Thresholds (avoidance time window, crystal slot count, decay and absorption rates) are content data, defined with the skill system.
- Depends on ADR-0030 (lock, qi transfer) and ADR-0035 (combat teleport); backstab and petrify-setup combos use the lock's field-of-view classification.
