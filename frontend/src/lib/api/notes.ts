import {
  cmdListNotes,
  cmdSaveNote,
  cmdDeleteNote,
  type NoteRecord,
  type NoteInput
} from '$lib/generated/commands';

export type { NoteRecord, NoteInput };

export async function listNotes(): Promise<NoteRecord[]> {
  return await cmdListNotes({});
}

export async function saveNote(input: NoteInput): Promise<NoteRecord> {
  return await cmdSaveNote({ input });
}

export async function deleteNote(id: string): Promise<void> {
  await cmdDeleteNote({ id });
}
