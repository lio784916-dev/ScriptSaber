import assert from "node:assert/strict";
import { test } from "node:test";

import { PreviewCommands } from "../src/preview-commands.ts";

test("coalesces a slider burst and protects newer input while an Engine scene is in flight", async () => {
  const firstRead = Promise.withResolvers();
  const releaseRead = Promise.withResolvers();
  const executed = [];
  const published = [];
  let leftControl = "0";
  let leftInEngine = "0";
  let reads = 0;

  const commands = new PreviewCommands({
    schedule: update => Promise.resolve().then(update),
    execute: async command => {
      executed.push(command);
      if (command.startsWith("speed left ")) leftInEngine = command.split(" ")[2];
    },
    refresh: async () => {
      const response = leftInEngine;
      if (++reads === 1) {
        firstRead.resolve();
        await releaseRead.promise;
      }
      if (!commands.hasPending("speed left")) leftControl = response;
      published.push({ response, leftControl });
    },
    onError: error => assert.fail(error),
  });

  for (let speed = 1; speed <= 6; speed++) {
    leftControl = String(speed);
    commands.set("speed left", () => `speed left ${speed}`);
  }
  commands.set("frame", () => "frame on");
  await firstRead.promise;

  for (let speed = 7; speed <= 12; speed++) {
    leftControl = String(speed);
    commands.set("speed left", () => `speed left ${speed}`);
  }
  commands.set("speed right", () => "speed right 8");
  let idle = false;
  const drained = commands.whenIdle().then(() => { idle = true; });
  await Promise.resolve();
  assert.equal(idle, false);
  assert.deepEqual(executed, ["speed left 6", "frame on"]);

  releaseRead.resolve();
  await drained;
  assert.deepEqual(executed, ["speed left 6", "frame on", "speed left 12", "speed right 8"]);
  assert.deepEqual(published, [
    { response: "6", leftControl: "12" },
    { response: "12", leftControl: "12" },
  ]);
});

test("waits for the editor queue and continues after a rejected command", async () => {
  const editor = Promise.withResolvers();
  const executed = [];
  const errors = [];
  const invalid = new Error("Invalid pose");
  let reads = 0;
  const commands = new PreviewCommands({
    schedule: update => editor.promise.then(update),
    execute: async command => {
      executed.push(command);
      if (command === "invalid pose") throw invalid;
    },
    refresh: async () => { reads++; },
    onError: error => errors.push(error),
  });

  commands.set("pose right", () => "invalid pose");
  await Promise.resolve();
  commands.set("speed right", () => "speed right 8");
  assert.equal(commands.hasPending("pose right"), true);
  assert.deepEqual(executed, []);
  editor.resolve();
  await commands.whenIdle();
  assert.deepEqual(executed, ["invalid pose", "speed right 8"]);
  assert.deepEqual(errors, [invalid]);
  assert.equal(reads, 1);

  commands.set("pose right", () => "pose right reset");
  await commands.whenIdle();
  assert.equal(commands.hasPending("pose right"), false);
  assert.deepEqual(executed, ["invalid pose", "speed right 8", "pose right reset"]);
  assert.equal(reads, 2);
});
